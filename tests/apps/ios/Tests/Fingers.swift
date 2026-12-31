import XCTest

/// Real fingers for the scenarios in tests/apps: asks the runner (ios.mjs) for the next move, makes it, answers.
final class Fingers: XCTestCase {
  let app = XCUIApplication(bundleIdentifier: "org.kasnak.app")
  var seen: [String] = []
  let server = "http://127.0.0.1:\(ProcessInfo.processInfo.environment["PORT"] ?? "8155")"

  func ask(_ path: String, _ body: [String: Any]? = nil) -> [String: Any]? {
    var r = URLRequest(url: URL(string: server + path)!, timeoutInterval: 3600)
    if let body { r.httpMethod = "POST"; r.httpBody = try? JSONSerialization.data(withJSONObject: body) }
    var answer: [String: Any]?
    let done = expectation(description: path)
    URLSession.shared.dataTask(with: r) { d, _, _ in
      answer = d.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
      done.fulfill()
    }.resume()
    wait(for: [done], timeout: 3600)
    return answer
  }
  func at(_ m: [String: Any], _ x: String = "x", _ y: String = "y") -> XCUICoordinate {
    XCUIApplication(bundleIdentifier: "com.apple.springboard").coordinate(withNormalizedOffset: .zero)
      .withOffset(CGVector(dx: m[x] as? Double ?? 0, dy: m[y] as? Double ?? 0))
  }
  /// The last element of these apps whose label or name matches: buttons of the system's own windows.
  func find(_ re: String, _ bundles: [String]) -> (label: String, frame: CGRect)? {
    seen = []
    for b in bundles {
      guard let root = try? XCUIApplication(bundleIdentifier: b).snapshot() else { continue }
      var hit: XCUIElementSnapshot?
      func walk(_ e: XCUIElementSnapshot) {
        if !e.label.isEmpty { seen.append(e.label) }
        if e.frame.width > 1, e.isEnabled, e.label.range(of: re, options: .regularExpression) != nil { hit = e }
        e.children.forEach(walk)
      }
      walk(root)
      if let hit { return (hit.label, hit.frame) }
      // a snapshot can end where another process draws (the file picker); a query goes on
      let whole = NSPredicate(format: "label MATCHES %@ AND enabled == true", (re.hasPrefix("^") ? "" : ".*") + re + (re.hasSuffix("$") ? "" : ".*"))
      let e = XCUIApplication(bundleIdentifier: b).descendants(matching: .any).matching(whole).firstMatch
      // not e.label and e.frame: when it goes away in between (the picker changes its list), those end the whole test
      if b == bundles[0], e.exists, let now = try? e.snapshot() { return (now.label, now.frame) }
    }
    return nil
  }

  /// Two fingers from place to place. XCTest's own pinch starts at the corners of an element, on the bars around the canvas,
  /// and has no public way to say where; these are the parts it makes its own gestures of.
  func twoFingers(_ ways: [(CGPoint, CGPoint)]) -> [String: Any] {
    typealias Touch = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Unmanaged<AnyObject>
    typealias Move = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Void
    typealias Lift = @convention(c) (AnyObject, Selector, Double) -> Void
    typealias Record = @convention(c) (AnyObject, Selector, NSString, Int) -> Unmanaged<AnyObject>
    typealias Send = @convention(c) (AnyObject, Selector, AnyObject, @escaping @convention(block) (Bool, NSError?) -> Void) -> Void
    func call<T>(_ o: AnyObject, _ name: String, _: T.Type) -> (T, Selector) { (unsafeBitCast((o as! NSObject).method(for: NSSelectorFromString(name)), to: T.self), NSSelectorFromString(name)) }
    func new(_ name: String) -> AnyObject { (NSClassFromString(name) as AnyObject).perform(NSSelectorFromString("alloc")).takeUnretainedValue() }
    guard let device = XCUIDevice.shared.perform(NSSelectorFromString("eventSynthesizer"))?.takeUnretainedValue() else { return ["error": "no way to send two fingers"] }
    let empty = new("XCSynthesizedEventRecord"), (record, r) = call(empty, "initWithName:interfaceOrientation:", Record.self)
    let event = record(empty, r, "two fingers", 1).takeUnretainedValue()
    let high = app.frame.height, turned = XCUIDevice.shared.orientation.isLandscape
    // these places are always those of the upright screen
    func upright(_ p: CGPoint) -> CGPoint { turned ? CGPoint(x: high - p.y, y: p.x) : p }
    for (from, to) in ways.map({ (upright($0.0), upright($0.1)) }) {
      let raw = new("XCPointerEventPath"), (touch, t) = call(raw, "initForTouchAtPoint:offset:", Touch.self)
      let path = touch(raw, t, from, 0).takeUnretainedValue(), (move, v) = call(path, "moveToPoint:atOffset:", Move.self), (lift, l) = call(path, "liftUpAtOffset:", Lift.self)
      for i in 1...20 { let k = Double(i) / 20; move(path, v, CGPoint(x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k), 0.1 + k * 0.5) }
      lift(path, l, 0.7)
      _ = event.perform(NSSelectorFromString("addPointerEventPath:"), with: path)
    }
    let done = expectation(description: "two fingers"), (send, s) = call(device, "synthesizeEvent:completion:", Send.self)
    var wrong: String?
    send(device, s, event) { ok, e in wrong = ok ? nil : "\(e?.localizedDescription ?? "not sent")"; done.fulfill() }
    wait(for: [done], timeout: 30)
    return wrong.map { ["error": $0] } ?? [:]
  }

  func make(_ m: [String: Any]) -> [String: Any] {
    switch m["do"] as? String ?? "" {
    case "tap": at(m).tap()
    case "hold": at(m).press(forDuration: m["seconds"] as? Double ?? 1)
    case "drag":
      at(m).press(forDuration: m["hold"] as? Double ?? 0.05, thenDragTo: at(m, "x1", "y1"), withVelocity: .init(m["speed"] as? Double ?? 400), thenHoldForDuration: 0.1)
    case "pinch":
      let (x, y) = (m["x"] as? Double ?? 0, m["y"] as? Double ?? 0), (a, b) = (m["from"] as? Double ?? 40, m["to"] as? Double ?? 100)
      return twoFingers([(CGPoint(x: x - a, y: y), CGPoint(x: x - b, y: y)), (CGPoint(x: x + a, y: y), CGPoint(x: x + b, y: y))])
    case "type":
      // typing without a field ends the whole test
      let focus = NSPredicate(format: "hasKeyboardFocus == true")
      if !app.keyboards.firstMatch.exists, !app.descendants(matching: .any).matching(focus).firstMatch.exists { return ["error": "no field has the keyboard"] }
      let text = m["text"] as? String ?? ""
      // numbers on the keys themselves: XCTest does not see the focus of a number field
      guard text.allSatisfy({ $0.isNumber || ".,-".contains($0) }) else { app.typeText(text); break }
      let keys = text.map { app.keyboards.keys[String($0)] }
      func there() -> Bool { keys.allSatisfy { $0.exists && $0.isHittable } }
      let numbers = app.keyboards.keys["numbers"].firstMatch
      if !there(), numbers.exists { numbers.tap() }
      if !there() { return ["error": "the keyboard on the screen has no keys for \(text): " + app.keyboards.keys.allElementsBoundByIndex.map(\.label).joined(separator: " ")] }
      keys.forEach { $0.tap() }
    case "return":
      // the keyboard for numbers has none: there people tap Done in the bar above it
      let names = NSPredicate(format: "label MATCHES[c] 'return|go|done|search|next|send|enter' OR identifier ==[c] 'Return'")
      let key = app.keyboards.buttons.matching(names).firstMatch
      let done = app.toolbars.buttons["Done"].firstMatch
      if key.exists && key.isHittable { key.tap() } else if done.exists { done.tap() } else {
        return ["error": "no Return and no Done: " + app.toolbars.buttons.allElementsBoundByIndex.map(\.label).joined(separator: ", ")]
      }
    case "key":
      var with: XCUIElement.KeyModifierFlags = []
      if m["ctrl"] as? Bool == true { with.insert(.control) }
      if m["shift"] as? Bool == true { with.insert(.shift) }
      if m["cmd"] as? Bool == true { with.insert(.command) }
      app.typeKey(m["key"] as? String ?? "", modifierFlags: with)
    case "keyboard": return ["open": app.keyboards.firstMatch.exists, "top": Double(app.keyboards.firstMatch.exists ? app.keyboards.firstMatch.frame.minY : 0)]
    case "rotate": XCUIDevice.shared.orientation = m["sideways"] as? Bool == true ? .landscapeLeft : .portrait
    case "home": XCUIDevice.shared.press(.home)
    case "front": app.activate()
    case "system":
      let end = Date().addingTimeInterval(m["seconds"] as? Double ?? 20)
      var before = CGRect.null // a window that still moves is not tapped; one that slides in tells its last place at once
      while Date() < end {
        let found = find(m["label"] as? String ?? "", m["apps"] as? [String] ?? ["org.kasnak.app"])
        if m["gone"] as? Bool == true {
          if found == nil { return [:] }
        } else if let e = found {
          if e.frame != before {
            before = e.frame
            usleep(900_000)
            continue
          }
          if m["look"] as? Bool != true {
            // XCTest cancels a question of the system by itself before a tap on a place; a tap on its own button is fine
            let same = NSPredicate(format: "label == %@", e.label)
            let asked = (m["apps"] as? [String] ?? []).map { b in
              let of = XCUIApplication(bundleIdentifier: b)
              return (m["question"] as? Bool == true ? of.buttons : of.alerts.buttons).matching(same).firstMatch // an iPad has questions that are no alerts
            }
            if let answer = asked.first(where: { $0.exists }) { answer.tap() } else { at(["x": Double(e.frame.midX), "y": Double(e.frame.midY)]).tap() }
          }
          return ["found": e.label, "x": Double(e.frame.midX), "y": Double(e.frame.minY), "h": Double(e.frame.height)]
        }
        usleep(300_000)
      }
      return ["error": "nothing named \(m["label"] ?? "") among: \(seen.suffix(60).joined(separator: " | "))"]
    case "tree": return ["tree": XCUIApplication(bundleIdentifier: m["app"] as? String ?? "org.kasnak.app").debugDescription] // to see why a name is not found
    case "shot": return ["png": XCUIScreen.main.screenshot().pngRepresentation.base64EncodedString()]
    default: return ["error": "unknown move"]
    }
    return [:]
  }

  func testMoves() {
    continueAfterFailure = true
    var answer: [String: Any] = ["ready": true]
    while let move = ask("/", answer), move["do"] as? String != "end" { answer = make(move) }
  }
}
