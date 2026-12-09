// The Dock exposes each app's own badge label through Accessibility.
import AppKit
import ApplicationServices
import CoreText

enum DockBadge: Equatable {
  case dot
  case count(String)

  init?(_ label: String) {
    let text = label.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !text.isEmpty else { return nil }
    let hasPlus = text.hasSuffix("+")
    let digits = hasPlus ? text.dropLast() : text[...]
    guard !digits.isEmpty, digits.allSatisfy(\.isWholeNumber) else {
      self = .dot
      return
    }
    var count = 0
    for digit in digits {
      guard let value = digit.wholeNumberValue, value < 10 else { self = .dot; return }
      count = min(100, count * 10 + value)
    }
    guard count > 0 else { return nil }
    self = .count(count > 99 ? "99+" : String(count) + (hasPlus ? "+" : ""))
  }

  static func current(for apps: Set<String>) -> [String: DockBadge]? {
    guard !apps.isEmpty, AXIsProcessTrusted() else { return [:] }
    guard let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first
    else { return nil }
    let root = AXUIElementCreateApplication(dock.processIdentifier)
    AXUIElementSetMessagingTimeout(root, 0.2)
    guard let list = elements(root).first(where: { string($0, kAXRoleAttribute) == kAXListRole }),
      let items = attribute(list, kAXChildrenAttribute) as? [AXUIElement]
    else { return nil }
    var badges: [String: DockBadge] = [:]
    for item in items {
      guard let badge = DockBadge(string(item, "AXStatusLabel")),
        string(item, kAXSubroleAttribute) == "AXApplicationDockItem",
        let url = attribute(item, kAXURLAttribute) as? URL,
        let id = Bundle(url: url)?.bundleIdentifier, apps.contains(id)
      else { continue }
      badges[id] = badge
    }
    return badges
  }

  func draw(in ctx: CGContext, side: CGFloat) {
    let line: CTLine?
    switch self {
    case .dot:
      line = nil
    case .count(let count):
      let text = NSAttributedString(string: count, attributes: [
        .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .bold),
        .foregroundColor: NSColor.white,
      ])
      line = CTLineCreateWithAttributedString(text)
    }
    let ink = line.map { CTLineGetBoundsWithOptions($0, .useGlyphPathBounds) } ?? .zero
    let height: CGFloat = line == nil ? 12 : 16
    let width = max(height, ceil(ink.width) + 8)
    let rect = CGRect(x: side - width - 1, y: side - height - 1, width: width, height: height)
    ctx.addPath(CGPath(roundedRect: rect, cornerWidth: height / 2, cornerHeight: height / 2, transform: nil))
    ctx.setFillColor(red: 0.82, green: 0.11, blue: 0.18, alpha: 1)
    ctx.setStrokeColor(gray: 1, alpha: 1)
    ctx.setLineWidth(1.5)
    ctx.drawPath(using: .fillStroke)
    if let line {
      ctx.textPosition = CGPoint(x: rect.midX - ink.midX, y: rect.midY - ink.midY)
      CTLineDraw(line, ctx)
    }
  }
}
