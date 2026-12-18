/*
 * Captures touches from the MP01's FT9392 through the libfprint driver's
 * own sensor code (focaltech_ft93xx/ft93xx-sensor.c), for tuning it.
 *
 *   ft93xx-capture OUTDIR TOUCHES [SECONDS]
 *
 * Per touch it waits up to SECONDS (default 60) for finger detection,
 * then writes, in OUTDIR:
 *   touch-NN.u16       the frame the driver takes (196 rows x 40 columns,
 *                      little-endian 16-bit)
 *   touch-NN-bg.u16    the no-finger frame it is taken against
 *   touch-NN-fK.u16    K more frames while the finger stays on
 *   touch-NN.pgm       the ridge image and skin mask the matcher gets
 * and one line per touch in OUTDIR/touches.log. The frames are biometric
 * data: keep them off the repository.
 */
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#include "ft93xx-sensor.h"

#define EXTRA_FRAMES 2

typedef struct
{
  GCancellable *c;
  int           seconds;
  GMutex        lock;
  GCond         cond;
  gboolean      done;
} Timer;

static gpointer
timer_thread (gpointer data)
{
  Timer *t = data;
  gint64 end = g_get_monotonic_time () + t->seconds * G_USEC_PER_SEC;

  g_mutex_lock (&t->lock);
  while (!t->done)
    if (!g_cond_wait_until (&t->cond, &t->lock, end))
      {
        g_cancellable_cancel (t->c);
        break;
      }
  g_mutex_unlock (&t->lock);
  return NULL;
}

static void
put (const char *dir, const char *name, const void *data, size_t size)
{
  g_autofree char *path = g_build_filename (dir, name, NULL);
  g_autoptr(GError) error = NULL;

  if (!g_file_set_contents (path, data, size, &error))
    g_printerr ("%s\n", error->message);
}

/* The sensor's spidev node, found by its devicetree compatible */
static char *
find_spidev (void)
{
  g_autoptr(GDir) d = g_dir_open ("/sys/class/spidev", 0, NULL);
  const char *name;

  while (d && (name = g_dir_read_name (d)))
    {
      g_autofree char *path = g_strdup_printf ("/sys/class/spidev/%s/device/of_node/compatible", name);
      g_autofree char *compat = NULL;
      gsize len;

      if (g_file_get_contents (path, &compat, &len, NULL) && !strcmp (compat, "focaltech,ft9392"))
        return g_strdup_printf ("/dev/%s", name);
    }
  return NULL;
}

static void
touched (void *data)
{
  g_print ("  finger detected\n");
}

int
main (int argc, char **argv)
{
  struct ft93xx_sensor s = { .spi = -1, .reset = -1, .irq = -1, .touched = touched };
  g_autoptr(GError) error = NULL;
  g_autofree uint16_t *frame = g_new (uint16_t, FT93XX_PIXELS);
  g_autofree uint8_t *img = g_new (uint8_t, FT93XX_IMAGE_SIZE);
  g_autoptr(GString) log = g_string_new (NULL);
  g_autofree char *spidev = find_spidev ();
  const char *dir;
  int touches, seconds, k, i, taken = 0;
  gint64 t0;

  if (argc < 3)
    {
      g_printerr ("usage: ft93xx-capture OUTDIR TOUCHES [SECONDS]\n");
      return 2;
    }
  dir = argv[1];
  touches = atoi (argv[2]);
  seconds = argc > 3 ? atoi (argv[3]) : 60;
  if (g_mkdir_with_parents (dir, 0700))
    {
      g_printerr ("%s: %s\n", dir, g_strerror (errno));
      return 1;
    }

  if (!spidev)
    {
      g_printerr ("no spidev node is bound to focaltech,ft9392\n");
      return 1;
    }
  t0 = g_get_monotonic_time ();
  if (!ft93xx_sensor_open (&s, spidev, &error))
    {
      g_printerr ("open: %s\n", error->message);
      ft93xx_sensor_close (&s);
      return 1;
    }
  g_print ("sensor %04x open in %" G_GINT64_FORMAT " ms: finger-detect DAC %u, image DAC %u, no-finger level %d\n",
           s.dev.preparation.identity.chip_id, (g_get_monotonic_time () - t0) / 1000, s.dev.fdt.analog.fdt_dac,
           s.image.dac, s.clean_level);
  g_string_append_printf (log, "open chip=%04x fdt_dac=%u image_dac=%u level=%d\n", s.dev.preparation.identity.chip_id,
                          s.dev.fdt.analog.fdt_dac, s.image.dac, s.clean_level);

  for (k = 0; k < touches; k++)
    {
      Timer t = { .c = g_cancellable_new (), .seconds = seconds };
      g_autofree char *name = NULL;
      g_autofree char *pgm = NULL;
      GThread *th;
      gboolean ok;
      double contact;

      g_print ("touch %d of %d: touch the side key and hold it until told to lift\n", k + 1, touches);
      g_mutex_init (&t.lock);
      g_cond_init (&t.cond);
      th = g_thread_new ("timer", timer_thread, &t);
      t0 = g_get_monotonic_time ();
      ok = ft93xx_sensor_touch (&s, frame, t.c, &error);
      g_mutex_lock (&t.lock);
      t.done = TRUE;
      g_cond_signal (&t.cond);
      g_mutex_unlock (&t.lock);
      g_thread_join (th);
      g_object_unref (t.c);
      if (!ok)
        {
          g_print ("  no touch: %s\n", error->message);
          g_string_append_printf (log, "touch %02d none %s\n", k, error->message);
          if (!g_error_matches (error, G_IO_ERROR, G_IO_ERROR_CANCELLED))
            break;
          g_clear_error (&error);
          continue;
        }
      name = g_strdup_printf ("touch-%02d.u16", k);
      put (dir, name, frame, sizeof (uint16_t) * FT93XX_PIXELS);
      g_free (name);
      name = g_strdup_printf ("touch-%02d-bg.u16", k);
      put (dir, name, s.background, sizeof (s.background));
      contact = ft93xx_normalise (frame, s.background, img);
      pgm = g_strdup_printf ("P5 %d %d 255\n", FT93XX_IMAGE_W, 2 * FT93XX_IMAGE_H);
      {
        g_autoptr(GByteArray) b = g_byte_array_new ();

        g_byte_array_append (b, (const guint8 *) pgm, strlen (pgm));
        g_byte_array_append (b, img, FT93XX_IMAGE_SIZE);
        g_free (name);
        name = g_strdup_printf ("touch-%02d.pgm", k);
        put (dir, name, b->data, b->len);
      }
      g_print ("  frame taken in %" G_GINT64_FORMAT " ms%s, contact %.2f\n", (g_get_monotonic_time () - t0) / 1000,
               s.held_taken ? " (finger already on)" : "", contact);
      g_string_append_printf (log, "touch %02d contact=%.3f held=%d dac=%u level=%d\n", k, contact, s.held_taken,
                              s.image.dac, s.clean_level);
      for (i = 1; i <= EXTRA_FRAMES; i++)
        {
          if (!ft93xx_sensor_frame (&s, frame, &error))
            break;
          g_free (name);
          name = g_strdup_printf ("touch-%02d-f%d.u16", k, i);
          put (dir, name, frame, sizeof (uint16_t) * FT93XX_PIXELS);
        }
      g_print ("  lift your thumb\n");
      if (error || !ft93xx_sensor_wait_lift (&s, NULL, &error))
        {
          g_print ("  %s\n", error->message);
          break;
        }
      taken++;
    }
  put (dir, "touches.log", log->str, log->len);
  ft93xx_sensor_close (&s);
  g_print ("%d touches in %s\n", taken, dir);
  return error ? 1 : 0;
}
