// The Mac owns recent app identities and page-specific detail controls.
// No executable paths or shortcuts come from the board.
import AppKit
import ApplicationServices

private struct DeckKey: Encodable {
  let token: UInt32
  let label: String
  var icon: [UInt8]
}
private struct DeckPage: Encodable {
  var title = "Recent apps"
  var notice = ""
  var detail = false
  var keys: [DeckKey] = []
}
private enum DeckTarget {
  case window(NSRunningApplication, AXUIElement)
  case pin(NSRunningApplication, window: AXUIElement, control: AXUIElement, title: String)
  case list(windows: Bool, start: Int)
}
private func clipped(_ value: String, _ bytes: Int) -> String {
  String(decoding: value.utf8.prefix(bytes), as: UTF8.self).trimmingCharacters(
    in: CharacterSet(charactersIn: "\u{fffd}"))
}

private final class StreamDeck {
  let workspace = NSWorkspace.shared
  let defaults = UserDefaults(suiteName: "local.token-cafe.stream-deck")!
  let windowsSupported: Set<String> = [
    codexBundle, claudeBundle, "com.stablyai.orca", "com.openai.chat", "com.apple.finder",
    "com.apple.Safari",
    "com.google.Chrome", "org.mozilla.firefox", "com.microsoft.edgemac",
    "company.thebrowser.Browser",
    "com.microsoft.VSCode", "com.todesktop.230313mzl4w4u92", "com.tinyspeck.slackmacgap",
    "com.googlecode.iterm2", "com.apple.Terminal", "com.apple.Notes", "com.apple.mail",
  ]
  var recent: [String] = []
  var actions: [UInt32: DeckTarget] = [:]
  var appKeys: [UInt32: String] = [:]
  var badges: [String: DockBadge] = [:]
  var selected: String?
  var nextToken: UInt32 = 10
  var observer: NSObjectProtocol?
  var page = DeckPage()
  var offset = 0

  init() {
    recent = Array((defaults.stringArray(forKey: "recentApps") ?? []).prefix(6))
    // Cold start: seed from the visible window stack in front-to-back order.
    // Subsequent activations, including apps without windows, set actual recency.
    if recent.count < 6,
      let windows = CGWindowListCopyWindowInfo(
        [.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]
    {
      for w in windows where (w[kCGWindowLayer as String] as? Int) == 0 {
        guard let pid = w[kCGWindowOwnerPID as String] as? Int32,
          let app = NSRunningApplication(processIdentifier: pid), let id = eligible(app),
          !recent.contains(id)
        else { continue }
        recent.append(id)
        if recent.count == 6 { break }
      }
    }
    if let front = workspace.frontmostApplication { record(front) }
    observer = workspace.notificationCenter.addObserver(
      forName: NSWorkspace.didActivateApplicationNotification,
      object: nil, queue: .main
    ) { [weak self] n in
      if let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication {
        self?.record(app)
      }
    }
  }

  func eligible(_ app: NSRunningApplication) -> String? {
    guard app.activationPolicy == .regular, let id = app.bundleIdentifier,
      id != "local.token-cafe.desktop", !id.isEmpty
    else { return nil }
    return id
  }
  func record(_ app: NSRunningApplication) {
    guard let id = eligible(app), recent.first != id else { return }
    recent.removeAll { $0 == id }
    recent.insert(id, at: 0)
    recent = Array(recent.prefix(6))
    defaults.set(recent, forKey: "recentApps")
  }
  func icon(_ url: URL, badge: DockBadge?) -> [UInt8] {
    let side = 44
    let image = workspace.icon(forFile: url.path)
    var rect = CGRect(x: 0, y: 0, width: side, height: side)
    guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
      return []
    }
    var pixels = [UInt8](repeating: 0, count: side * side * 4)
    return pixels.withUnsafeMutableBytes { raw in
      guard
        let ctx = CGContext(
          data: raw.baseAddress, width: side, height: side, bitsPerComponent: 8,
          bytesPerRow: side * 4, space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue)
      else { return [] }
      ctx.setFillColor(red: 37 / 255, green: 45 / 255, blue: 61 / 255, alpha: 1)
      let bounds = CGRect(x: 0, y: 0, width: side, height: side)
      ctx.fill(bounds)
      ctx.interpolationQuality = .high
      ctx.draw(cg, in: bounds)
      badge?.draw(in: ctx, side: CGFloat(side))
      var rgb565 = [UInt8]()
      rgb565.reserveCapacity(side * side * 2)
      for i in stride(from: 0, to: raw.count, by: 4) {
        let r = UInt16(raw[i] >> 3)
        let g = UInt16(raw[i + 1] >> 2)
        let b = UInt16(raw[i + 2] >> 3)
        let pixel = (r << 11) | (g << 5) | b
        rgb565.append(UInt8(truncatingIfNeeded: pixel))
        rgb565.append(UInt8(pixel >> 8))
      }
      return rgb565
    }
  }
  func allocateToken() -> UInt32 {
    defer { nextToken += 1 }
    return nextToken
  }
  func add(_ label: String, _ target: DeckTarget) {
    let token = allocateToken()
    actions[token] = target
    page.keys.append(DeckKey(token: token, label: clipped(label, 64), icon: []))
  }
  func apps() {
    selected = nil
    actions.removeAll()
    page = DeckPage()
    // Back can display the previous grid while this refresh is in flight.
    // Keep each app's token attached to its bundle even when the grid reorders.
    badges = DockBadge.current(for: Set(recent)) ?? badges
    let previous = appKeys
    appKeys.removeAll()
    for id in recent {
      guard let url = workspace.urlForApplication(withBundleIdentifier: id) else { continue }
      let name = running(id)?.localizedName ?? url.deletingPathExtension().lastPathComponent
      let token = previous.first { $0.value == id }?.key ?? allocateToken()
      appKeys[token] = id
      page.keys.append(DeckKey(token: token, label: clipped(name, 64), icon: icon(url, badge: badges[id])))
    }
    if page.keys.isEmpty { page.notice = "Switch to a Mac app, then reopen Stream Deck." }
  }
  func refreshBadges() -> DeckPage? {
    guard !page.detail, let current = DockBadge.current(for: Set(appKeys.values)), current != badges
    else { return nil }
    for index in page.keys.indices {
      guard let id = appKeys[page.keys[index].token], current[id] != badges[id],
        let url = workspace.urlForApplication(withBundleIdentifier: id)
      else { continue }
      page.keys[index].icon = icon(url, badge: current[id])
    }
    badges = current
    return page
  }
  func windows(_ app: NSRunningApplication) -> [AXUIElement] {
    let root = AXUIElementCreateApplication(app.processIdentifier)
    AXUIElementSetMessagingTimeout(root, 0.4)
    return (attribute(root, kAXWindowsAttribute) as? [AXUIElement]) ?? []
  }
  func showApps(notice: String = "") {
    if page.detail { apps() }
    page.notice = notice
  }
  func details(_ app: NSRunningApplication, start: Int = 0, showWindows: Bool = false) {
    guard let id = app.bundleIdentifier, windowsSupported.contains(id) else {
      showApps()
      return
    }
    guard AXIsProcessTrusted() else {
      showApps(notice: "Enable macOS Accessibility for app controls.")
      return
    }
    var detail = DeckPage(title: clipped(app.localizedName ?? "App", 64), notice: "", detail: true)
    var items: [(String, DeckTarget)] = []
    let hasPins = id == codexBundle || id == claudeBundle
    let listingPins = hasPins && !showWindows
    if listingPins {
      detail.title = clipped("\(app.localizedName ?? "App") · Pinned", 64)
      let root = AXUIElementCreateApplication(app.processIdentifier)
      AXUIElementSetMessagingTimeout(root, 0.4)
      _ = AXUIElementSetAttributeValue(root, "AXManualAccessibility" as CFString, kCFBooleanTrue)
      pauseForAppUpdate()
      do {
        guard let window = focusedWindow(root) else { throw PinError.unavailable }
        let pins = try pinnedControls(window: window, bundle: id, expandSection: true)
        for (row, control) in zip(pins.rows, pins.controls) where !row.title.isEmpty {
          items.append((row.title, .pin(app, window: window, control: control, title: row.title)))
        }
        if items.isEmpty { detail.notice = "No pinned sessions" }
      } catch {
        detail.notice = id == claudeBundle ? "Show the Claude Code sidebar, then try again." : "Show the Pinned sidebar, then try again."
      }
      if !windows(app).isEmpty {
        if items.isEmpty { items.append(("Refresh pins", .list(windows: false, start: 0))) }
        items.append(("Windows", .list(windows: true, start: 0)))
      }
    } else {
      for (i, w) in windows(app).enumerated() {
        let title = normalizedTitle(string(w, kAXTitleAttribute))
        items.append((title.isEmpty ? "Window \(i+1)" : title, .window(app, w)))
      }
      if items.isEmpty { detail.notice = "No windows available" }
      if hasPins { items.append(("Pinned sessions", .list(windows: false, start: 0))) }
    }
    guard !items.isEmpty else {
      showApps(notice: detail.notice)
      return
    }
    selected = id
    actions.removeAll()
    page = detail
    let perPage = items.count > 6 ? 5 : 6
    offset = start < items.count ? start : 0
    for (label, target) in items.dropFirst(offset).prefix(perPage) { add(label, target) }
    if items.count > 6 {
      add(listingPins ? "More" : "More windows", .list(windows: showWindows, start: offset + perPage >= items.count ? 0 : offset + perPage))
    }
  }
  func running(_ id: String) -> NSRunningApplication? {
    NSRunningApplication.runningApplications(withBundleIdentifier: id).first { !$0.isTerminated }
  }
  func focus(_ app: NSRunningApplication) -> Bool {
    app.unhide()
    if !app.isActive { _ = app.activate(options: []) }
    let limit = Date().addingTimeInterval(1)
    while !app.isActive && Date() < limit {
      RunLoop.current.run(until: Date().addingTimeInterval(0.04))
    }
    return app.isActive && !app.isTerminated
  }
  // LaunchServices completes asynchronously. Keep the main queue free so a
  // newly launched app can activate and its workspace notifications can arrive.
  func open(_ id: String, reply: @escaping (DeckPage) -> Void) {
    guard let url = workspace.urlForApplication(withBundleIdentifier: id) else {
      apps()
      page.notice = "App unavailable"
      reply(page)
      return
    }
    var finished = false
    func finish(_ app: NSRunningApplication?) {
      guard !finished else { return }
      finished = true
      if let app, app.bundleIdentifier == id, focus(app) {
        details(app)
      } else {
        page.notice = "Could not focus app"
      }
      reply(page)
    }
    let config = NSWorkspace.OpenConfiguration()
    config.activates = true
    workspace.openApplication(at: url, configuration: config) { app, _ in
      DispatchQueue.main.async { finish(app) }
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 6) { finish(nil) }
  }

  func handle(_ token: UInt32, reply: @escaping (DeckPage) -> Void) {
    if token == 1 || token == 3 {
      apps()
      reply(page)
      return
    }
    if let id = appKeys[token] {
      if page.detail { apps() }
      open(id, reply: reply)
      return
    }
    guard let target = actions[token] else {
      page.notice = "Selection expired. Choose again."
      reply(page)
      return
    }
    switch target {
    case .window(let app, let window):
      guard !app.isTerminated, windows(app).contains(where: { CFEqual($0, window) }), focus(app)
      else {
        if app.isTerminated { apps() } else { details(app, start: offset, showWindows: true) }
        page.notice = "Window unavailable"
        break
      }
      if attribute(window, kAXMinimizedAttribute) as? Bool == true {
        _ = AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString, kCFBooleanFalse)
      }
      let result = AXUIElementPerformAction(window, kAXRaiseAction as CFString)
      page.notice = result == .success ? "Window raised" : "Could not raise window"
    case .pin(let app, let window, let control, let title):
      do {
        guard !app.isTerminated, let id = app.bundleIdentifier, focus(app) else { throw PinError.unavailable }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        try navigatePinned(window: window, root: root, app: app, bundle: id,
                           selection: .named(control: control, title: title))
        page.notice = "Opened " + clipped(title, 72)
      } catch {
        if app.isTerminated { apps(); page.notice = "App closed" }
        else { details(app, start: offset); page.notice = "Could not open that pin. Choose again." }
      }
    case .list(let showWindows, let next):
      if let id = selected, let app = running(id) {
        details(app, start: next, showWindows: showWindows)
      } else {
        apps()
        page.notice = "App closed"
      }
    }
    reply(page)
  }
}

// The main run loop receives activation notifications even when the deck is closed.
// Read commands sequentially; a blocking app launch never stalls the Rust UI.
func runStreamDeck() -> Never {
  let deck = StreamDeck()
  DispatchQueue.global().async {
    while let line = readLine(), let token = UInt32(line) {
      let completed = DispatchSemaphore(value: 0)
      DispatchQueue.main.async {
        func finish(_ page: DeckPage?) {
          if let data = try? JSONEncoder().encode(page) {
            FileHandle.standardOutput.write(data)
            FileHandle.standardOutput.write(Data([10]))
          }
          completed.signal()
        }
        if token == 0 { finish(deck.refreshBadges()) } else { deck.handle(token, reply: finish) }
      }
      completed.wait()
    }
    exit(0)
  }
  RunLoop.main.run()
  exit(0)
}
