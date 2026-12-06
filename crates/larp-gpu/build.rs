//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    // The byte-offset view hardware tests need the Agility SDK's runtime
    // (`ID3D12Device15`), which the system runtime of Windows 11 24H2 has
    // not: with LARP_D3D12_AGILITY set, export the two data symbols its
    // loader reads from test executables. `D3D12\D3D12Core.dll` must lie
    // beside them, as beside `larp.exe` (`apps/larp/src/agility.rs`).
    println!("cargo:rerun-if-env-changed=LARP_D3D12_AGILITY");
    if std::env::var_os("LARP_D3D12_AGILITY").is_some_and(|v| v != "0") {
        println!("cargo:rustc-link-arg=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg=/EXPORT:D3D12SDKPath,DATA");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        .compile("larp_d3d12ma");
}
