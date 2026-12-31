// swift-tools-version: 6.4
import PackageDescription

// The iPhone app's way to a Mac (docs/spec-ios.md §8.3): the crate
// apps/ios/phone for Swift, and the connection through the relay. It's a
// package of its own because it doesn't resolve before
// apps/ios/scripts/build-phone.sh has made the framework. The Mac app goes
// the same way to a Forge on another Mac.
let package = Package(
    name: "ForgePhone",
    platforms: [.iOS(.v27), .macOS(.v27)],
    products: [
        .library(name: "ForgePhone", targets: ["ForgePhone"]),
    ],
    dependencies: [
        .package(path: "../ForgeKit"),
    ],
    targets: [
        .binaryTarget(name: "ForgePhoneFFI", path: "ForgePhoneFFI.xcframework"),
        .target(
            name: "ForgePhone",
            dependencies: ["ForgePhoneFFI", .product(name: "ForgeLink", package: "ForgeKit")]),
        .testTarget(name: "ForgePhoneTests", dependencies: ["ForgePhone", .product(name: "ForgeKit", package: "ForgeKit")]),
    ],
    swiftLanguageModes: [.v6]
)
