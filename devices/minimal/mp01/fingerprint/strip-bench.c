/*
 * Offline bench for the strip-sensor matcher (goodixmilan/milan-match.c).
 *
 *   strip-bench image W H RECORDS LABELS     records are ridge images and masks
 *   strip-bench raw RECORDS LABELS           records are FT9392 frames and their
 *                                            backgrounds, normalised by the driver
 *
 * LABELS has "finger role" per record, role e (enrolled) or p (probe). Each
 * finger's enrolled touches make its template; every probe is scored against
 * every template. Prints "contact share" per probe ("fta" below the driver's
 * minimum contact), then "gen|imp score probe finger".
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ft93xx-image.h"
#include "milan-match.h"

/* focaltech_ft93xx's minimum contact for a capture */
#define MIN_CONTACT 0.35

int
main (int argc, char **argv)
{
  int raw = argc == 4 && !strcmp (argv[1], "raw"), w, h, n = 0, i, j, nf = 0;
  size_t rec, isz;
  char (*finger)[64] = NULL, (*names)[64] = NULL, role[8];
  char *roles = NULL;
  uint8_t *imgs = NULL;
  double *contact = NULL;
  FILE *f, *l;

  if (!raw && !(argc == 6 && !strcmp (argv[1], "image")))
    {
      fprintf (stderr, "usage: strip-bench image W H RECORDS LABELS | raw RECORDS LABELS\n");
      return 2;
    }
  w = raw ? FT93XX_IMAGE_W : atoi (argv[2]);
  h = raw ? FT93XX_IMAGE_H : atoi (argv[3]);
  isz = 2 * (size_t) w * h;
  rec = raw ? 2 * sizeof (uint16_t) * FT93XX_PIXELS : isz;
  f = fopen (argv[raw ? 2 : 4], "rb");
  l = fopen (argv[raw ? 3 : 5], "r");
  if (!f || !l)
    return 1;
  for (;;)
    {
      char name[64];
      uint8_t *buf = malloc (rec);

      if (fscanf (l, "%63s %7s", name, role) != 2 || fread (buf, 1, rec, f) != rec)
        {
          free (buf);
          break;
        }
      finger = realloc (finger, sizeof (*finger) * (n + 1));
      roles = realloc (roles, n + 1);
      imgs = realloc (imgs, isz * (n + 1));
      contact = realloc (contact, sizeof (double) * (n + 1));
      strcpy (finger[n], name);
      roles[n] = role[0];
      contact[n] = 1;
      if (raw)
        contact[n] = ft93xx_normalise ((uint16_t *) buf, (uint16_t *) buf + FT93XX_PIXELS, imgs + isz * n);
      else
        memcpy (imgs + isz * n, buf, isz);
      free (buf);
      for (j = 0; j < nf && strcmp (names[j], name); j++)
        ;
      if (j == nf)
        {
          names = realloc (names, sizeof (*names) * (nf + 1));
          strcpy (names[nf++], name);
        }
      n++;
    }

  struct milan_template **tm = calloc (nf, sizeof (*tm));
  for (j = 0; j < nf; j++)
    {
      struct milan_view **views = calloc (n, sizeof (*views));
      int nv = 0;

      for (i = 0; i < n; i++)
        if (roles[i] == 'e' && !strcmp (finger[i], names[j]))
          views[nv++] = milan_view_new (imgs + isz * i, w, h);
      tm[j] = milan_template_new (views, nv);
      for (i = 0; i < nv; i++)
        milan_view_free (views[i]);
      free (views);
      fprintf (stderr, "%s: %d enrolled\n", names[j], nv);
    }
  for (i = 0; i < n; i++)
    {
      struct milan_view *p;

      if (roles[i] != 'p')
        continue;
      printf ("contact %.3f %d %s\n", contact[i], i, finger[i]);
      if (contact[i] < MIN_CONTACT)
        {
          printf ("fta %d %s\n", i, finger[i]);
          continue;
        }
      p = milan_view_new (imgs + isz * i, w, h);
      for (j = 0; j < nf; j++)
        {
          float share;
          int view;
          struct milan_pose pose;
          float s = milan_template_match (tm[j], p, &share, &view, &pose);

          printf ("%s %.6f %d %s %d %.6f %.6f %.6f %.6f\n", strcmp (finger[i], names[j]) ? "imp" : "gen", s, i,
                  names[j], view, pose.a, pose.dx, pose.dy, share);
        }
      fflush (stdout);
      milan_view_free (p);
    }
  return 0;
}
