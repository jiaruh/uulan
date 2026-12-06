// swift-tools-version:5.9
import PackageDescription

// UulanMac: the Mac host and viewer, as a static library for the Rust `uulan` app
// (client/, which links it from build.rs).
let package = Package(
    name: "UulanHost",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "UulanMac", type: .static, targets: ["UulanMac"]),
    ],
    targets: [
        // The C interface of the Rust app's functions Swift calls (client/src/mac/net_ffi.rs).
        .target(name: "CUulan", path: "Sources/CUulan"),
        .target(
            name: "UulanMac",
            dependencies: ["CUulan"],
            path: "Sources/UulanMac",
            linkerSettings: [
                .linkedFramework("ScreenCaptureKit"),
                .linkedFramework("VideoToolbox"),
                .linkedFramework("CoreMedia"),
                .linkedFramework("CoreVideo"),
                .linkedFramework("AppKit"),
                .linkedFramework("IOKit"),
                .linkedFramework("SystemConfiguration"),
            ]
        )
    ]
)
