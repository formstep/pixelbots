// swift-tools-version: 6.4
import PackageDescription

// Everything of the iPhone app that needs no iPhone (docs/spec-ios.md §8.3).
// It has no package from outside. The Mac app (apps/mac) is built on it too:
// what only that has is in the folders Desk and Local.
let package = Package(
    name: "ForgeKit",
    defaultLocalization: "en",
    platforms: [.iOS(.v27), .macOS(.v27)],
    products: [
        .library(name: "ForgeKit", targets: ["ForgeStore", "ForgeUI", "ForgeDemo", "ForgeText"]),
        // What the package ForgePhone is written against.
        .library(name: "ForgeLink", targets: ["ForgeLink", "ForgeWire"]),
    ],
    targets: [
        .target(name: "ForgeWire"),
        .target(name: "ForgeText", dependencies: ["ForgeWire"]),
        .target(name: "ForgeLink", dependencies: ["ForgeWire"]),
        .target(name: "ForgeStore", dependencies: ["ForgeLink", "ForgeText"]),
        .target(
            name: "ForgeDemo", dependencies: ["ForgeLink", "ForgeText"],
            resources: [.process("Factories"), .process("Pictures")]),
        .target(
            name: "ForgeUI", dependencies: ["ForgeStore", "ForgeText"],
            // The typeface and its license, as they came.
            resources: [.copy("Fonts")]),
        // The repository's own files, which the tests hold the code against.
        .target(name: "Repository", path: "Tests/Repository"),
        // Every kind of ask with every field, which its reader and its screen
        // are both held to.
        .target(name: "AskSamples", dependencies: ["ForgeWire"], path: "Tests/AskSamples"),
        .testTarget(
            name: "ForgeWireTests", dependencies: ["ForgeWire", "Repository", "AskSamples"]),
        .testTarget(name: "ForgeLinkTests", dependencies: ["ForgeLink", "Repository"]),
        .testTarget(
            name: "ForgeTextTests", dependencies: ["ForgeText", "Repository", "AskSamples"]),
        .testTarget(
            name: "ForgeStoreTests",
            dependencies: ["ForgeStore", "ForgeDemo", "Repository", "AskSamples"]),
        .testTarget(
            name: "ForgeUITests",
            dependencies: ["ForgeUI", "ForgeDemo", "Repository", "AskSamples"]),
    ],
    swiftLanguageModes: [.v6]
)
