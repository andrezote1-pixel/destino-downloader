// swift-tools-version:5.7
import PackageDescription

let package = Package(
  name: "tauri-plugin-destino-ios",
  platforms: [
    .macOS(.v10_15),
    .iOS(.v16),
  ],
  products: [
    .library(
      name: "tauri-plugin-destino-ios",
      type: .static,
      targets: ["tauri-plugin-destino-ios"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(
      name: "tauri-plugin-destino-ios",
      dependencies: [
        .byName(name: "Tauri")
      ],
      path: "Sources")
  ]
)
