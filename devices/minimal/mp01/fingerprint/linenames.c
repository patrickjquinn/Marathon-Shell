/* Test shim: names the MP01's fingerprint lines as the r22 devicetree does
 * (GPIO8 FP_INT, GPIO10 FP_RST_N) on a kernel whose devicetree has no line
 * names. LD_PRELOAD it; nothing else changes. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <linux/gpio.h>
#include <stdarg.h>
#include <string.h>

int
ioctl (int fd, int req, ...)
{
  static int (*real) (int, int, ...);
  va_list ap;
  void *arg;
  int r;

  va_start (ap, req);
  arg = va_arg (ap, void *);
  va_end (ap);
  if (!real)
    real = dlsym (RTLD_NEXT, "ioctl");
  r = real (fd, req, arg);
  if (r == 0 && (unsigned) req == (unsigned) GPIO_V2_GET_LINEINFO_IOCTL)
    {
      struct gpio_v2_line_info *li = arg;
      struct gpiochip_info ci;

      if (real (fd, GPIO_GET_CHIPINFO_IOCTL, &ci) == 0 && !strcmp (ci.name, "gpiochip0") && !li->name[0])
        {
          if (li->offset == 8)
            strcpy (li->name, "FP_INT");
          else if (li->offset == 10)
            strcpy (li->name, "FP_RST_N");
        }
    }
  return r;
}
