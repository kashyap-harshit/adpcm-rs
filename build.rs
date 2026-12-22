fn main() {
    cc::Build::new()
        .file("vendor/adpcm/adpcm.c")
        .include("vendor/adpcm")
        // adpcm.c uses pre-ANSI K&R function definitions, which GCC 15+
        // rejects under its default C23/gnu23 mode.
        .flag_if_supported("-std=gnu11")
        // Avoid warning noise from the unmodified 1992 reference source.
        .warnings(false)
        .compile("adpcm_ref");

    println!("cargo:rerun-if-changed=vendor/adpcm/adpcm.c");
    println!("cargo:rerun-if-changed=vendor/adpcm/adpcm.h");
}
