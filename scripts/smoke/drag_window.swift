// Drag a process's window by a point near its top, the way a person would,
// and print where the window was before and after, as JSON. For the smoke
// test: posting mouse events needs Accessibility permission, which the
// output reports as "trusted".
//
// usage: drag_window <pid> <y in the window> <dx> <dy> [<x in the window>]
// x counts from the window's left edge, or from its right edge when it's
// negative; without it the drag starts at the middle.
// (build it with swiftc, or run it with swift drag_window.swift ...)

import AppKit
import ApplicationServices

let args = CommandLine.arguments
guard args.count == 5 || args.count == 6, let pid = Int32(args[1]), let y = Double(args[2]), let dx = Double(args[3]), let dy = Double(args[4]),
      args.count == 5 || Double(args[5]) != nil else {
    print("usage: drag_window <pid> <y in the window> <dx> <dy> [<x in the window>]")
    exit(2)
}
let x: Double? = args.count == 6 ? Double(args[5]) : nil

/// The process's largest normal window, in screen points from the top left.
func frame() -> CGRect? {
    let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
    var best: CGRect?
    for w in list {
        guard (w[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              (w[kCGWindowLayer as String] as? NSNumber)?.intValue == 0,
              let b = w[kCGWindowBounds as String] as? NSDictionary,
              let r = CGRect(dictionaryRepresentation: b as CFDictionary) else { continue }
        if best.map({ r.width * r.height > $0.width * $0.height }) ?? true { best = r }
    }
    return best
}

func post(_ type: CGEventType, _ p: CGPoint) {
    guard let e = CGEvent(mouseEventSource: CGEventSource(stateID: .hidSystemState), mouseType: type, mouseCursorPosition: p, mouseButton: .left) else { return }
    if type != .mouseMoved {
        e.setIntegerValueField(.mouseEventClickState, value: 1)
    }
    e.post(tap: .cghidEventTap)
}

func box(_ r: CGRect) -> [Double] { [r.minX, r.minY, r.width, r.height] }

var out: [String: Any] = ["trusted": AXIsProcessTrusted()]
if let before = frame() {
    out["before"] = box(before)
    let sx: Double = x.map { $0 < 0 ? Double(before.maxX) + $0 : Double(before.minX) + $0 } ?? Double(before.midX)
    let start = CGPoint(x: sx, y: before.minY + y)
    out["at"] = [sx - Double(before.minX), y] as [Double]
    post(.mouseMoved, start)
    usleep(300_000)
    post(.leftMouseDown, start)
    // The page asks the app to start the drag; give that a moment.
    usleep(600_000)
    let steps = 30
    for i in 1...steps {
        let t = Double(i) / Double(steps)
        post(.leftMouseDragged, CGPoint(x: start.x + dx * t, y: start.y + dy * t))
        usleep(16_000)
    }
    usleep(300_000)
    post(.leftMouseUp, CGPoint(x: start.x + dx, y: start.y + dy))
    usleep(800_000)
    if let after = frame() {
        out["after"] = box(after)
    }
} else {
    out["error"] = "no window found for process \(pid)"
}
let data = try JSONSerialization.data(withJSONObject: out)
print(String(decoding: data, as: UTF8.self))
