// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "ParaDLApp",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .executable(name: "ParaDLApp", targets: ["ParaDLApp"])
    ],
    targets: [
        .executableTarget(
            name: "ParaDLApp",
            path: "Sources/ParaDLApp"
        )
    ]
)
