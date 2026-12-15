//! The voices' engine (sherpa-onnx, through `mnemo-voice`) is a set of shared libraries
//! that its build copies beside the built program. This tells the program to look for
//! them there (and, in a Mac app bundle, in `Contents/Frameworks`).

fn main() {
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path");
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        }
        Ok("linux") => println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN"),
        _ => {}
    }
}
