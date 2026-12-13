// Routes feedback codes from the game (see include/stellings.h) to haptics and, later, audio.

import UIKit

@MainActor
final class FeedbackRouter {
    private let selection: UISelectionFeedbackGenerator
    private let light: UIImpactFeedbackGenerator
    private let medium: UIImpactFeedbackGenerator
    private let heavy: UIImpactFeedbackGenerator
    private let notification: UINotificationFeedbackGenerator

    init(view: UIView) {
        if #available(iOS 17.5, *) {
            selection = UISelectionFeedbackGenerator(view: view)
            light = UIImpactFeedbackGenerator(style: .light, view: view)
            medium = UIImpactFeedbackGenerator(style: .medium, view: view)
            heavy = UIImpactFeedbackGenerator(style: .heavy, view: view)
            notification = UINotificationFeedbackGenerator(view: view)
        } else {
            selection = UISelectionFeedbackGenerator()
            light = UIImpactFeedbackGenerator(style: .light)
            medium = UIImpactFeedbackGenerator(style: .medium)
            heavy = UIImpactFeedbackGenerator(style: .heavy)
            notification = UINotificationFeedbackGenerator()
        }
    }

    /// Wakes the Taptic Engine so the next event plays without delay.
    func prepare() {
        selection.prepare()
        light.prepare()
        medium.prepare()
        heavy.prepare()
        notification.prepare()
    }

    func handle(_ code: UInt32) {
        let kind = code & UInt32(STELLINGS_FEEDBACK_KIND_MASK)
        let value = Int32(code & UInt32(STELLINGS_FEEDBACK_VALUE_MASK))
        switch kind {
        case UInt32(STELLINGS_FEEDBACK_HAPTIC):
            haptic(value)
        case UInt32(STELLINGS_FEEDBACK_SOUND):
            // AUDIO: sound cue `value` (STELLINGS_SOUND_*). The planned route is the Rust audio
            // crate inside stellings_frame (see the AUDIO marker in shells/ios/src/lib.rs), which then
            // stops sending sound codes here. AVAudioSession is set to .ambient in AppDelegate.
            break
        case UInt32(STELLINGS_FEEDBACK_MUSIC):
            // AUDIO: route music `value` (STELLINGS_MUSIC_*) to the audio crate here.
            break
        default:
            break
        }
    }

    private func haptic(_ value: Int32) {
        switch value {
        case STELLINGS_HAPTIC_SELECTION:
            selection.selectionChanged()
            selection.prepare()
        case STELLINGS_HAPTIC_LIGHT:
            light.impactOccurred()
            light.prepare()
        case STELLINGS_HAPTIC_MEDIUM:
            medium.impactOccurred()
            medium.prepare()
        case STELLINGS_HAPTIC_HEAVY:
            heavy.impactOccurred()
            heavy.prepare()
        case STELLINGS_HAPTIC_SUCCESS:
            notification.notificationOccurred(.success)
            notification.prepare()
        case STELLINGS_HAPTIC_ERROR:
            notification.notificationOccurred(.error)
            notification.prepare()
        default:
            break
        }
    }
}
