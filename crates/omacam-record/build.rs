// SPDX-License-Identifier: GPL-3.0-or-later
fn main() {
    println!("cargo:rerun-if-changed=src/yuv.c");
    #[cfg(feature = "libyuv")]
    libyuv();
}

/// Build the libyuv filter and link libyuv, failing with a clear message
/// where libyuv or the functions the filter needs are missing.
#[cfg(feature = "libyuv")]
fn libyuv() {
    println!("cargo:rerun-if-changed=src/libyuv_probe.c");
    let mut build = cc::Build::new();
    // Probe libyuv first, so its -L comes before GStreamer's in the final
    // link: a libyuv installed in its own prefix wins over an older one
    // in a directory GStreamer's .pc also names. libyuv ships a pkg-config
    // file in some distributions only (not in Ubuntu 24.04's): without
    // one, link -lyuv from the default paths.
    let (found, mut link_paths) = match pkg_config::probe_library("libyuv") {
        Ok(yuv) => {
            build.includes(&yuv.include_paths);
            ("pkg-config found libyuv", yuv.link_paths)
        }
        Err(_) => {
            println!("cargo:rustc-link-lib=yuv");
            ("pkg-config found no libyuv", Vec::new())
        }
    };
    let video = pkg_config::probe_library("gstreamer-video-1.0")
        .expect("the libyuv feature needs the GStreamer video headers (gstreamer-video-1.0)");
    build.file("src/yuv.c").includes(&video.include_paths);
    link_paths.extend(video.link_paths);
    // An older libyuv lacks the matrix conversion: say so here rather than
    // in a compiler or linker error.
    if let Err(why) = links_libyuv(&build, &link_paths) {
        panic!(
            "the libyuv feature needs libyuv with ARGBToI420Matrix, kArgbH709Constants and \
             kAbgrH709Constants (headers and library): {found}, but src/libyuv_probe.c, \
             which uses them, didn't build against -lyuv:\n{why}"
        );
    }
    build.compile("omacam_yuv");
}

/// Compile and link src/libyuv_probe.c, which uses what src/yuv.c uses
/// from libyuv, with the link search paths in the order Cargo gets them.
/// Err holds the compiler's messages.
#[cfg(feature = "libyuv")]
fn links_libyuv(build: &cc::Build, link_paths: &[std::path::PathBuf]) -> Result<(), String> {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let compiler = build.get_compiler();
    let mut cmd = compiler.to_command();
    cmd.arg("src/libyuv_probe.c")
        .arg("-o")
        .arg(out.join("libyuv_probe"));
    for dir in link_paths {
        cmd.arg("-L").arg(dir);
    }
    cmd.arg("-lyuv");
    // output(), not status(): the compiler's stdout must not reach Cargo,
    // which reads this script's stdout for directives.
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )),
        Err(e) => Err(format!("{cmd:?}: {e}")),
    }
}
