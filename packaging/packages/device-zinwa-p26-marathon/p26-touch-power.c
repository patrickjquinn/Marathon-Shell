// p26-gpiopw: drive the P26 touch power rails high and keep holding them.
// GPIO27 = display touchscreen power, GPIO159 = keyboard-face touchpad power.
// Uses the GPIO character device (v2 uAPI) so no DT changes are needed.
#include <errno.h>
#include <fcntl.h>
#include <linux/gpio.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

static int set_high(int cfd, unsigned int offset, int *line_fd)
{
    struct gpio_v2_line_request req;
    memset(&req, 0, sizeof(req));
    req.offsets[0] = offset;
    req.num_lines = 1;
    strcpy(req.consumer, "p26-gpiopw");
    req.config.flags = GPIO_V2_LINE_FLAG_OUTPUT;
    req.config.num_attrs = 1;
    req.config.attrs[0].attr.id = GPIO_V2_LINE_ATTR_ID_OUTPUT_VALUES;
    req.config.attrs[0].attr.values = 1;
    req.config.attrs[0].mask = 1;
    if (ioctl(cfd, GPIO_V2_GET_LINE_IOCTL, &req) < 0) {
        fprintf(stderr, "gpio %u: get line: %s\n", offset, strerror(errno));
        return -1;
    }
    *line_fd = req.fd;
    fprintf(stderr, "gpio %u: high\n", offset);
    return 0;
}

int main(void)
{
    int cfd = open("/dev/gpiochip0", O_RDONLY | O_CLOEXEC);
    if (cfd < 0) { perror("open /dev/gpiochip0"); return 1; }
    struct gpiochip_info info;
    if (ioctl(cfd, GPIO_GET_CHIPINFO_IOCTL, &info) < 0) { perror("chipinfo"); return 1; }
    fprintf(stderr, "chip: %s, %u lines\n", info.name, info.lines);
    int fd27 = -1, fd159 = -1;
    set_high(cfd, 27, &fd27);
    set_high(cfd, 159, &fd159);
    if (fd27 < 0 && fd159 < 0) return 1;
    for (;;) pause();
}
