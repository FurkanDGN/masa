import ActivityKit
import AppKit

typealias State = MasaAttributes.ContentState

/// Holds the one activity Masa has; all changes pass through here in order.
actor Island {
    static let shared = Island()
    private var activity: Activity<MasaAttributes>?
    private var wanted: State?
    private var born = Date.distantPast
    private var failed = false
    private var leaving: Task<Void, Never>?

    func clear() async {
        for old in Activity<MasaAttributes>.activities {
            await old.end(nil, dismissalPolicy: .immediate)
        }
    }

    func show(_ state: State) async {
        let quiet = state.working + state.waiting == 0
        wanted = quiet ? nil : state
        leaving?.cancel()
        leaving = nil
        if quiet {
            guard let activity else { return }
            await activity.update(ActivityContent(state: state, staleDate: nil))
            leaving = Task {
                try? await Task.sleep(for: .seconds(20))
                if !Task.isCancelled { await self.finish() }
            }
            return
        }
        dropFailed()
        if let activity {
            // One the user has put away stays away until everything is quiet again.
            await activity.update(ActivityContent(state: state, staleDate: nil))
        } else {
            start(state)
        }
    }

    private func finish() async {
        guard wanted == nil, let gone = activity else { return }
        activity = nil
        await gone.end(nil, dismissalPolicy: .immediate)
    }

    /// macOS may refuse a start while Masa is behind other apps.
    func retry() {
        dropFailed()
        if activity == nil, let wanted { start(wanted) }
    }

    /// macOS takes one away at once when it cannot draw it; the user could not have been that quick.
    private func dropFailed() {
        guard let activity, activity.activityState != .active else { return }
        if failed { self.activity = nil }
    }

    private func watch(_ activity: Activity<MasaAttributes>) {
        failed = false
        Task {
            for await state in activity.activityStateUpdates where state != .active {
                self.failed = Date.now.timeIntervalSince(self.born) < 3
                if self.failed { NSLog("Masa: macOS kapsülü çizemedi, yeniden denenecek") }
                return
            }
        }
    }

    private func start(_ state: State) {
        guard Date.now.timeIntervalSince(born) > 15 else { return }
        do {
            activity = try Activity.request(
                attributes: MasaAttributes(), content: ActivityContent(state: state, staleDate: nil))
            born = .now
            if let activity { watch(activity) }
        } catch {
            NSLog("Masa: üst çubuk açılamadı: %@", "\(error)")
        }
    }
}

nonisolated(unsafe) private var states: AsyncStream<State>.Continuation?

nonisolated(unsafe) private var ending: DispatchSourceSignal?

/// macOS keeps the activity of an app that is gone, with buttons that do nothing.
private func leave() {
    states?.finish()
    let gone = DispatchSemaphore(value: 0)
    Task.detached {
        await Island.shared.clear()
        gone.signal()
    }
    _ = gone.wait(timeout: .now() + 1)
}

@_cdecl("ada_basla")
public func adaStart(_ pressed: @escaping @convention(c) (UnsafePointer<CChar>) -> Void) {
    Host.pressed = { parts in
        guard let data = try? JSONEncoder().encode(parts) else { return }
        String(decoding: data, as: UTF8.self).withCString(pressed)
    }
    let (stream, continuation) = AsyncStream<State>.makeStream(bufferingPolicy: .bufferingNewest(1))
    states = continuation
    Task.detached {
        await Island.shared.clear()
        for await state in stream { await Island.shared.show(state) }
    }
    NotificationCenter.default.addObserver(
        forName: NSApplication.didBecomeActiveNotification, object: nil, queue: nil
    ) { _ in Task.detached { await Island.shared.retry() } }
    NotificationCenter.default.addObserver(
        forName: NSApplication.willTerminateNotification, object: nil, queue: nil
    ) { _ in leave() }
    // An empty handler, not SIG_IGN: the agents Masa starts would inherit that.
    signal(SIGTERM) { _ in }
    let source = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .global())
    source.setEventHandler {
        leave()
        signal(SIGTERM, SIG_DFL)
        raise(SIGTERM)
    }
    source.resume()
    ending = source
}

/// Nothing working and nothing waiting takes it away after a moment.
@_cdecl("ada_goster")
public func adaShow(_ json: UnsafePointer<CChar>) {
    let data = Data(String(cString: json).utf8)
    do {
        states?.yield(try JSONDecoder().decode(State.self, from: data))
    } catch {
        NSLog("Masa: üst çubuk okunamadı: %@", "\(error)")
    }
}
