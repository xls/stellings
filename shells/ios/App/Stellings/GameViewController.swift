// Hosts the Rust game on a CAMetalLayer. Drives frames with CADisplayLink, forwards touches,
// keys, size, scale and safe area, and routes feedback to haptics and (later) audio.
// All calls into Rust happen on the main thread.

import QuartzCore
import UIKit

/// A view whose backing layer is a CAMetalLayer. wgpu renders into this layer.
final class MetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
}

/// Breaks the retain cycle between CADisplayLink and the view controller.
@MainActor
private final class DisplayLinkProxy: NSObject {
    weak var target: GameViewController?
    init(_ target: GameViewController) {
        self.target = target
        super.init()
    }
    @objc func step(_ link: CADisplayLink) { target?.step(link) }
}

final class GameViewController: UIViewController {
    private var game: OpaquePointer?
    private var startupFailed = false
    private var displayLink: CADisplayLink?
    private var lastTimestamp: CFTimeInterval?
    private var sentSize: (UInt32, UInt32) = (0, 0)
    private var sentScale: CGFloat = 0
    private var sentInsets: [Float] = []
    private var active = true
    private lazy var feedback = FeedbackRouter(view: view)
    private var feedbackBuffer = [UInt32](repeating: 0, count: 64)

    private var metalView: MetalView { view as! MetalView }

    // MARK: - View lifecycle

    override func loadView() {
        let v = MetalView()
        v.backgroundColor = .black
        v.isOpaque = true
        v.isMultipleTouchEnabled = true
        v.metalLayer.isOpaque = true
        view = v
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        // Window moves to another screen (AirPlay, Stage Manager on an external display).
        registerForTraitChanges([UITraitDisplayScale.self]) { (self: Self, _: UITraitCollection) in
            self.syncLayout()
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        becomeFirstResponder()
        startDisplayLink()
    }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        stopDisplayLink()
    }

    deinit {
        displayLink?.invalidate()
        if let game { stellings_destroy(game) }
    }

    // MARK: - Size, scale and safe area

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        syncLayout()
    }

    override func viewSafeAreaInsetsDidChange() {
        super.viewSafeAreaInsetsDidChange()
        syncLayout()
    }

    /// Rotation, fold and unfold, Split View, Slide Over and Stage Manager window resizes.
    override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        coordinator.animate(alongsideTransition: { _ in
            self.syncLayout()
        }, completion: { _ in
            self.syncLayout()
        })
    }

    /// Sends the current drawable size, scale and safe area to the game. Creates the game on the first non-empty layout.
    private func syncLayout() {
        guard isViewLoaded else { return }
        var scale = view.traitCollection.displayScale
        if scale <= 0 { scale = 2 }
        if view.contentScaleFactor != scale { view.contentScaleFactor = scale }
        if metalView.metalLayer.contentsScale != scale { metalView.metalLayer.contentsScale = scale }

        let width = UInt32(max(0, (view.bounds.width * scale).rounded()))
        let height = UInt32(max(0, (view.bounds.height * scale).rounded()))
        guard width > 0, height > 0 else { return }

        if game == nil {
            createGame(width: width, height: height, scale: scale)
        }
        guard let game else { return }

        if scale != sentScale {
            stellings_set_scale(game, Float(scale))
            sentScale = scale
        }
        if sentSize != (width, height) {
            stellings_resize(game, width, height)
            sentSize = (width, height)
        }
        let i = view.safeAreaInsets
        let insets = [i.left, i.top, i.right, i.bottom].map { Float($0 * scale) }
        if insets != sentInsets {
            stellings_set_safe_area(game, insets[0], insets[1], insets[2], insets[3])
            sentInsets = insets
        }
    }

    private func createGame(width: UInt32, height: UInt32, scale: CGFloat) {
        guard !startupFailed else { return }
        let layer = Unmanaged.passUnretained(metalView.metalLayer).toOpaque()
        let assets = Bundle.main.resourcePath ?? ""
        game = assets.withCString { stellings_create(layer, width, height, Float(scale), $0) }
        if game == nil {
            startupFailed = true
            NSLog("Stellings: the game could not start (no Metal device or no surface)")
            return
        }
        sentSize = (width, height)
        sentScale = scale
        // Progress and settings live in Application Support, which iCloud and device backups include.
        if let game, let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first {
            dir.path(percentEncoded: false).withCString { stellings_set_data_dir(game, $0) }
        }
        feedback.prepare()
    }

    // MARK: - Frame loop

    private func startDisplayLink() {
        guard displayLink == nil else { return }
        let link = CADisplayLink(target: DisplayLinkProxy(self), selector: #selector(DisplayLinkProxy.step(_:)))
        // ProMotion: up to 120 Hz. Needs CADisableMinimumFrameDurationOnPhone in Info.plist on iPhone.
        let maxRate = Float(view.window?.windowScene?.screen.maximumFramesPerSecond ?? 120)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, maxRate), maximum: maxRate, preferred: maxRate)
        link.isPaused = !active
        link.add(to: .main, forMode: .common)
        displayLink = link
        lastTimestamp = nil
    }

    private func stopDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
        lastTimestamp = nil
    }

    fileprivate func step(_ link: CADisplayLink) {
        guard let game, active else { return }
        let now = link.timestamp
        let dt = lastTimestamp.map { max(0, now - $0) } ?? 0
        lastTimestamp = now
        stellings_frame(game, dt)
        drainFeedback(game)
    }

    private func drainFeedback(_ game: OpaquePointer) {
        let capacity = UInt32(feedbackBuffer.count)
        while true {
            let n = feedbackBuffer.withUnsafeMutableBufferPointer { stellings_poll_feedback(game, $0.baseAddress, capacity) }
            for k in 0..<Int(n) { feedback.handle(feedbackBuffer[k]) }
            if n < capacity { break }
        }
    }

    // MARK: - App lifecycle (called by SceneDelegate)

    /// The scene resigns active or enters the background. No GPU work after this call.
    func pauseGame() {
        active = false
        displayLink?.isPaused = true
        lastTimestamp = nil
        if let game { stellings_pause(game) }
    }

    /// The scene is active again.
    func resumeGame() {
        active = true
        lastTimestamp = nil
        if let game { stellings_resume(game) }
        displayLink?.isPaused = false
        feedback.prepare()
        syncLayout()
    }

    // MARK: - Touches

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: STELLINGS_TOUCH_BEGAN)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: STELLINGS_TOUCH_MOVED)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: STELLINGS_TOUCH_ENDED)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        forward(touches, phase: STELLINGS_TOUCH_CANCELLED)
    }

    private func forward(_ touches: Set<UITouch>, phase: Int32) {
        guard let game else { return }
        let scale = view.contentScaleFactor
        for t in touches {
            let p = t.location(in: view)
            // A UITouch object stays the same from began to ended, so its identity is a stable id.
            let id = UInt64(UInt(bitPattern: ObjectIdentifier(t)))
            stellings_touch(game, id, phase, Float(p.x * scale), Float(p.y * scale))
        }
    }

    // MARK: - Hardware keyboard (iPad keyboards, Magic Keyboard)

    override var canBecomeFirstResponder: Bool { true }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var unhandled = Set<UIPress>()
        for press in presses {
            if let game, let key = press.key, let code = Self.keyCode(key) {
                stellings_key(game, code)
            } else {
                unhandled.insert(press)
            }
        }
        if !unhandled.isEmpty { super.pressesBegan(unhandled, with: event) }
    }

    private static func keyCode(_ key: UIKey) -> Int32? {
        if !key.modifierFlags.intersection([.command, .control, .alternate]).isEmpty { return nil }
        switch key.keyCode {
        case .keyboardP, .keyboardSpacebar: return STELLINGS_KEY_PAUSE
        case .keyboardF: return STELLINGS_KEY_FAST_FORWARD
        case .keyboardR: return STELLINGS_KEY_RESTART
        case .keyboardN: return STELLINGS_KEY_NUKE
        case .keyboardReturnOrEnter, .keyboardPageDown: return STELLINGS_KEY_NEXT_LEVEL
        case .keyboardPageUp: return STELLINGS_KEY_PREV_LEVEL
        case .keyboard1: return STELLINGS_KEY_JOB_0 + 0
        case .keyboard2: return STELLINGS_KEY_JOB_0 + 1
        case .keyboard3: return STELLINGS_KEY_JOB_0 + 2
        case .keyboard4: return STELLINGS_KEY_JOB_0 + 3
        case .keyboard5: return STELLINGS_KEY_JOB_0 + 4
        case .keyboard6: return STELLINGS_KEY_JOB_0 + 5
        case .keyboard7: return STELLINGS_KEY_JOB_0 + 6
        case .keyboard8: return STELLINGS_KEY_JOB_0 + 7
        default: return nil
        }
    }

    // MARK: - System UI

    override var prefersStatusBarHidden: Bool { true }
    override var prefersHomeIndicatorAutoHidden: Bool { true }
    override var preferredScreenEdgesDeferringSystemGestures: UIRectEdge { .all }

    override var supportedInterfaceOrientations: UIInterfaceOrientationMask {
        traitCollection.userInterfaceIdiom == .pad ? .all : .allButUpsideDown
    }
}
