// Shared by the app (plugin-ios) and the widget (ios-widget): keep both copies equal.
// (A test in the mobile crate checks it.)

import Foundation

#if canImport(ActivityKit)
  import ActivityKit
#endif

/// What the lock screen shows.
struct DestinoStatus: Codable, Hashable {
  var active: Int = 0
  var waiting: Int = 0
  var done: Int = 0
  var speed: Double = 0
  var progress: Double = 0
  var name: String = ""
  var eta: Int? = nil
  var lastDone: String? = nil
  /// Seconds since 1970.
  var updated: Double = 0
}

enum DestinoShared {
  static let defaultGroup = "group.br.destino.downloader.mobile"
  static let key = "destino.status"

  /// AltStore and SideStore rename the app group (they add the team ID) and list the new
  /// name in the app's Info.plist (ALTAppGroups).
  static var group: String {
    var bundles: [Bundle] = [Bundle.main]
    // The widget lives inside the app: Destino.app/PlugIns/DestinoWidget.appex
    let app = Bundle.main.bundleURL.deletingLastPathComponent().deletingLastPathComponent()
    if app.pathExtension == "app", let b = Bundle(url: app) { bundles.append(b) }
    for b in bundles {
      if let groups = b.object(forInfoDictionaryKey: "ALTAppGroups") as? [String] {
        if let g = groups.first(where: { $0.hasPrefix(defaultGroup) }) ?? groups.first {
          return g
        }
      }
    }
    return defaultGroup
  }

  static var defaults: UserDefaults? { UserDefaults(suiteName: group) }

  static func save(_ s: DestinoStatus) {
    guard let d = defaults, let data = try? JSONEncoder().encode(s) else { return }
    d.set(data, forKey: key)
  }

  static func load() -> DestinoStatus? {
    guard let data = defaults?.data(forKey: key) else { return nil }
    return try? JSONDecoder().decode(DestinoStatus.self, from: data)
  }

  static func size(_ b: Double) -> String {
    func f(_ v: Double, _ d: Int) -> String {
      String(format: "%.\(d)f", v).replacingOccurrences(of: ".", with: ",")
    }
    if b >= 1_073_741_824 { return f(b / 1_073_741_824, 2) + " GB" }
    if b >= 1_048_576 { return f(b / 1_048_576, 1) + " MB" }
    return "\(max(1, Int(b / 1024))) KB"
  }

  static func time(_ s: Int) -> String {
    if s >= 3600 { return "\(s / 3600) h \((s % 3600) / 60) min" }
    if s >= 60 { return "\((s + 30) / 60) min" }
    return "\(s) s"
  }

  static func percent(_ p: Double) -> String { "\(Int((min(max(p, 0), 1) * 100).rounded()))%" }

  /// "45% · 4,1 MB/s · faltam 3 min"
  static func line(_ s: DestinoStatus) -> String {
    var parts = [percent(s.progress)]
    if s.speed > 0 { parts.append(size(s.speed) + "/s") }
    if let eta = s.eta, eta > 0 { parts.append("faltam " + time(eta)) }
    return parts.joined(separator: " · ")
  }

  static func title(_ s: DestinoStatus) -> String {
    if s.active == 0 { return s.lastDone.map { "Concluído: " + $0 } ?? "Nada baixando" }
    if s.active == 1 { return s.name }
    return "\(s.active) baixando"
  }
}

#if canImport(ActivityKit)
  @available(iOS 16.1, *)
  struct DestinoActivityAttributes: ActivityAttributes {
    public typealias ContentState = DestinoStatus
  }
#endif
