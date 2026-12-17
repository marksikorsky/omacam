/* SPDX-License-Identifier: GPL-3.0-or-later */
/*
 * Built, never run, by build.rs and scripts/check.sh: it compiles and
 * links where libyuv has everything src/yuv.c uses from it, with the same
 * headers. Older libyuv releases lack ARGBToI420Matrix and its constants.
 */
#include <libyuv/convert.h>
#include <libyuv/convert_from_argb.h>
#include <libyuv/scale.h>

int main(void)
{
    unsigned char p[64] = {0};
    const struct ArgbConstants *m = p[0] ? &kAbgrH709Constants : &kArgbH709Constants;
    int r = RAWToARGB(p, 3, p, 4, 1, 1) | RGB24ToARGB(p, 3, p, 4, 1, 1);
    r |= ARGBToI420Matrix(p, 8, p, 2, p, 1, p, 1, m, 2, 2);
    r |= I420Scale(p, 2, p, 1, p, 1, 2, 2, p, 2, p, 1, p, 1, 2, 2, kFilterBox);
    return r;
}
