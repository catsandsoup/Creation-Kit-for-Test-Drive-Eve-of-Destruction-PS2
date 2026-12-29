// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "EODCreationKit",
    platforms: [
        .macOS(.v15)
    ],
    products: [
        .executable(name: "EODCreationKit", targets: ["EODCreationKit"])
    ],
    targets: [
        .target(
            name: "CEodFfi",
            path: "Sources/CEodFfi",
            publicHeadersPath: "include"
        ),
        .executableTarget(
            name: "EODCreationKit",
            dependencies: ["CEodFfi"],
            path: "Sources/EODCreationKit",
            linkerSettings: [
                .unsafeFlags([
                    "-L", "../../target/release",
                    "-leod_ffi"
                ]),
                .linkedFramework("Metal"),
                .linkedFramework("MetalKit"),
                .linkedFramework("IOSurface"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration")
            ]
        ),
        .testTarget(
            name: "EODCreationKitTests",
            dependencies: ["EODCreationKit"],
            path: "Tests/EODCreationKitTests"
        )
    ]
)
