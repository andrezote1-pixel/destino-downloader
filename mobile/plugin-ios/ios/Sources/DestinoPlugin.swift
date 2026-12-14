import AVFoundation
import ActivityKit
import Foundation
import SwiftRs
import Tauri
import UIKit
import WebKit
import WidgetKit

struct StatusArgs: Decodable {
  let active: Int
  let waiting: Int
  let done: Int
  let speed: Double
  let progress: Double
  let name: String
  let eta: Int?
  let lastDone: String?
}

/// Keeps Destino running in the background and with the screen locked while something
/// downloads (a silent sound, like other sideloaded torrent apps do), and shows the progress
/// on the lock screen: Live Activity, Dynamic Island and widgets.
class DestinoPlugin: Plugin {
  private var player: AVAudioPlayer?
  private var lastShape = ""
  private var lastWidgetReload = Date.distantPast
  private var lastActivityUpdate = Date.distantPast
  private var stopLater: DispatchWorkItem?
  private var task: UIBackgroundTaskIdentifier = .invalid
  private var running = false

  @objc public override func load(webview: WKWebView) {
    NotificationCenter.default.addObserver(
      self, selector: #selector(interrupted(_:)),
      name: AVAudioSession.interruptionNotification, object: nil)
    NotificationCenter.default.addObserver(
      self, selector: #selector(wentBackground),
      name: UIApplication.didEnterBackgroundNotification, object: nil)
    // Activities left from a previous run (the app was closed while downloading).
    if #available(iOS 16.1, *) {
      Task {
        for activity in Activity<DestinoActivityAttributes>.activities {
          await activity.end(dismissalPolicy: .immediate)
        }
      }
    }
  }

  @objc public func setStatus(_ invoke: Invoke) throws {
    let a = try invoke.parseArgs(StatusArgs.self)
    let s = DestinoStatus(
      active: a.active, waiting: a.waiting, done: a.done, speed: a.speed, progress: a.progress,
      name: a.name, eta: a.eta, lastDone: a.lastDone, updated: Date().timeIntervalSince1970)
    DispatchQueue.main.async { self.apply(s) }
    invoke.resolve()
  }

  private func apply(_ s: DestinoStatus) {
    DestinoShared.save(s)
    keepAwake(s.active > 0)
    reloadWidgets(s)
    if #available(iOS 16.1, *) { updateActivity(s) }
  }

  // MARK: Background

  private func keepAwake(_ on: Bool) {
    if on {
      stopLater?.cancel()
      stopLater = nil
      if !running { startSound() }
    } else if running && stopLater == nil {
      // A little grace: the next download of a queue usually starts right away.
      let work = DispatchWorkItem { [weak self] in
        self?.stopSound()
        self?.stopLater = nil
      }
      stopLater = work
      DispatchQueue.main.asyncAfter(deadline: .now() + 20, execute: work)
    }
  }

  private func startSound() {
    do {
      let session = AVAudioSession.sharedInstance()
      // Mixes with other sounds: the user's music keeps playing.
      try session.setCategory(.playback, mode: .default, options: [.mixWithOthers])
      try session.setActive(true)
      if player == nil {
        player = try AVAudioPlayer(data: DestinoPlugin.silence())
        player?.numberOfLoops = -1
        player?.volume = 0
      }
      player?.play()
      running = true
    } catch {
      NSLog("Destino: sem áudio de fundo: \(error)")
    }
  }

  private func stopSound() {
    player?.stop()
    running = false
    try? AVAudioSession.sharedInstance().setActive(false, options: [.notifyOthersOnDeactivation])
    endTask()
  }

  @objc private func interrupted(_ note: Notification) {
    guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
      let type = AVAudioSession.InterruptionType(rawValue: raw)
    else { return }
    // A call or an alarm stopped the sound: start again when it ends.
    if type == .ended && running {
      DispatchQueue.main.async {
        try? AVAudioSession.sharedInstance().setActive(true)
        self.player?.play()
      }
    }
  }

  @objc private func wentBackground() {
    // Extra time while the sound starts (or to finish saving when nothing downloads).
    if task == .invalid {
      task = UIApplication.shared.beginBackgroundTask(withName: "Destino") { [weak self] in
        self?.endTask()
      }
    }
  }

  private func endTask() {
    if task != .invalid {
      UIApplication.shared.endBackgroundTask(task)
      task = .invalid
    }
  }

  /// One second of silence, 8 kHz mono 16-bit WAV.
  static func silence() -> Data {
    let rate: UInt32 = 8000
    let samples = Data(count: Int(rate) * 2)
    var d = Data()
    func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
    func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
    d.append(contentsOf: Array("RIFF".utf8))
    u32(36 + UInt32(samples.count))
    d.append(contentsOf: Array("WAVEfmt ".utf8))
    u32(16)
    u16(1)
    u16(1)
    u32(rate)
    u32(rate * 2)
    u16(2)
    u16(16)
    d.append(contentsOf: Array("data".utf8))
    u32(UInt32(samples.count))
    d.append(samples)
    return d
  }

  // MARK: Widgets

  private func reloadWidgets(_ s: DestinoStatus) {
    // iOS limits how often widgets reload: only when something visible changed, or every
    // 2 minutes while downloading.
    let shape = "\(s.active)/\(s.waiting)/\(s.done)/\(s.name)/\(s.lastDone ?? "")"
    let now = Date()
    if shape != lastShape || (s.active > 0 && now.timeIntervalSince(lastWidgetReload) > 120) {
      lastShape = shape
      lastWidgetReload = now
      WidgetCenter.shared.reloadAllTimelines()
    }
  }

  // MARK: Live Activity

  @available(iOS 16.1, *)
  private func updateActivity(_ s: DestinoStatus) {
    guard ActivityAuthorizationInfo().areActivitiesEnabled else { return }
    let current = Activity<DestinoActivityAttributes>.activities.first
    if s.active > 0 {
      if let activity = current {
        let now = Date()
        guard now.timeIntervalSince(lastActivityUpdate) >= 2 else { return }
        lastActivityUpdate = now
        Task { await activity.update(using: s) }
      } else {
        lastActivityUpdate = Date()
        _ = try? Activity<DestinoActivityAttributes>.request(
          attributes: DestinoActivityAttributes(), contentState: s, pushType: nil)
      }
    } else if let activity = current {
      var final = s
      if s.waiting == 0 { final.progress = 1 }
      // Shows "Concluído" for a while, then leaves the lock screen.
      Task {
        await activity.end(
          using: final, dismissalPolicy: .after(Date().addingTimeInterval(15 * 60)))
      }
    }
  }
}

@_cdecl("init_plugin_destino_ios")
public func initPlugin() -> Plugin {
  return DestinoPlugin()
}
