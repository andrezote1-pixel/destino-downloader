import ActivityKit
import SwiftUI
import WidgetKit

private let green = Color(red: 0.13, green: 0.77, blue: 0.37)

// MARK: Lock screen and home screen widgets

struct DestinoEntry: TimelineEntry {
  let date: Date
  let status: DestinoStatus?
}

struct DestinoProvider: TimelineProvider {
  func placeholder(in context: Context) -> DestinoEntry {
    DestinoEntry(
      date: Date(),
      status: DestinoStatus(
        active: 2, waiting: 1, done: 3, speed: 4_200_000, progress: 0.45, name: "Arquivo.zip",
        eta: 180))
  }

  func getSnapshot(in context: Context, completion: @escaping (DestinoEntry) -> Void) {
    completion(
      context.isPreview ? placeholder(in: context) : DestinoEntry(date: Date(), status: current()))
  }

  func getTimeline(in context: Context, completion: @escaping (Timeline<DestinoEntry>) -> Void) {
    let entry = DestinoEntry(date: Date(), status: current())
    // The app asks for a reload whenever something changes.
    completion(Timeline(entries: [entry], policy: .after(Date().addingTimeInterval(30 * 60))))
  }

  /// A status that stopped changing long ago is old: the app was closed.
  private func current() -> DestinoStatus? {
    guard var s = DestinoShared.load() else { return nil }
    if s.active > 0 && Date().timeIntervalSince1970 - s.updated > 10 * 60 {
      s.active = 0
      s.speed = 0
    }
    return s
  }
}

struct DestinoWidgetView: View {
  @Environment(\.widgetFamily) var family
  let entry: DestinoEntry

  var body: some View {
    let s = entry.status ?? DestinoStatus()
    switch family {
    case .accessoryCircular:
      if s.active > 0 {
        Gauge(value: s.progress) {
          Image(systemName: "arrow.down")
        } currentValueLabel: {
          Text("\(Int((s.progress * 100).rounded()))")
        }
        .gaugeStyle(.accessoryCircularCapacity)
      } else {
        ZStack {
          AccessoryWidgetBackground()
          Image(systemName: s.done > 0 ? "checkmark" : "arrow.down.circle")
            .font(.title2)
        }
      }
    case .accessoryInline:
      if s.active > 0 {
        Text("⬇︎ \(DestinoShared.percent(s.progress)) · \(s.active) baixando")
      } else {
        Text(s.done > 0 ? "Destino: \(s.done) concluído(s)" : "Destino: nada baixando")
      }
    case .accessoryRectangular:
      VStack(alignment: .leading, spacing: 2) {
        Text(DestinoShared.title(s)).font(.headline).lineLimit(1)
        if s.active > 0 {
          ProgressView(value: s.progress)
          Text(DestinoShared.line(s)).font(.caption).lineLimit(1)
        } else {
          Text(s.waiting > 0 ? "\(s.waiting) na fila" : "Destino").font(.caption)
        }
      }
    default:
      home(s)
    }
  }

  @ViewBuilder func home(_ s: DestinoStatus) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      HStack {
        Image(systemName: "arrow.down.circle.fill").foregroundColor(green)
        Text("Destino").font(.headline)
      }
      Spacer(minLength: 0)
      Text(DestinoShared.title(s)).font(.subheadline).bold().lineLimit(2)
      if s.active > 0 {
        ProgressView(value: s.progress).tint(green)
        Text(DestinoShared.line(s)).font(.caption2).foregroundColor(.secondary).lineLimit(1)
      } else {
        Text(s.waiting > 0 ? "\(s.waiting) na fila" : "\(s.done) concluído(s)")
          .font(.caption2).foregroundColor(.secondary)
      }
    }
    .padding(family == .systemSmall ? 0 : 4)
  }
}

struct DestinoStatusWidget: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: "DestinoStatus", provider: DestinoProvider()) { entry in
      if #available(iOS 17.0, *) {
        DestinoWidgetView(entry: entry).containerBackground(.fill.tertiary, for: .widget)
      } else {
        DestinoWidgetView(entry: entry).padding()
      }
    }
    .configurationDisplayName("Destino")
    .description("Os downloads do Destino.")
    .supportedFamilies([
      .accessoryCircular, .accessoryRectangular, .accessoryInline, .systemSmall, .systemMedium,
    ])
  }
}

// MARK: Live Activity (lock screen and Dynamic Island)

@available(iOS 16.1, *)
struct DestinoLiveActivity: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: DestinoActivityAttributes.self) { context in
      let s = context.state
      VStack(alignment: .leading, spacing: 8) {
        HStack {
          Image(systemName: s.active > 0 ? "arrow.down.circle.fill" : "checkmark.circle.fill")
            .foregroundColor(green)
          Text(DestinoShared.title(s)).font(.headline).lineLimit(1)
          Spacer()
          if s.waiting > 0 {
            Text("+\(s.waiting) na fila").font(.caption).foregroundColor(.secondary)
          }
        }
        ProgressView(value: s.progress).tint(green)
        Text(s.active > 0 ? DestinoShared.line(s) : "Concluído").font(.caption)
          .foregroundColor(.secondary)
      }
      .padding()
      .activityBackgroundTint(Color.black.opacity(0.6))
      .activitySystemActionForegroundColor(green)
    } dynamicIsland: { context in
      let s = context.state
      return DynamicIsland {
        DynamicIslandExpandedRegion(.leading) {
          Image(systemName: "arrow.down.circle.fill").foregroundColor(green).font(.title2)
        }
        DynamicIslandExpandedRegion(.trailing) {
          Text(DestinoShared.percent(s.progress)).font(.title3).bold()
        }
        DynamicIslandExpandedRegion(.center) {
          Text(DestinoShared.title(s)).font(.headline).lineLimit(1)
        }
        DynamicIslandExpandedRegion(.bottom) {
          VStack(spacing: 4) {
            ProgressView(value: s.progress).tint(green)
            Text(DestinoShared.line(s)).font(.caption).foregroundColor(.secondary)
          }
        }
      } compactLeading: {
        Image(systemName: "arrow.down").foregroundColor(green)
      } compactTrailing: {
        Text(DestinoShared.percent(s.progress)).font(.caption2)
      } minimal: {
        Image(systemName: s.active > 0 ? "arrow.down" : "checkmark").foregroundColor(green)
      }
    }
  }
}

@main
struct DestinoWidgets: WidgetBundle {
  var body: some Widget {
    DestinoStatusWidget()
    if #available(iOS 16.1, *) {
      DestinoLiveActivity()
    }
  }
}
