// One window scene with the game view controller. Forwards scene lifecycle to the game.

import UIKit

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private var gameController: GameViewController? { window?.rootViewController as? GameViewController }

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options connectionOptions: UIScene.ConnectionOptions) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: windowScene)
        window.rootViewController = GameViewController()
        window.makeKeyAndVisible()
        self.window = window
    }

    func sceneDidBecomeActive(_ scene: UIScene) {
        gameController?.resumeGame()
    }

    func sceneWillResignActive(_ scene: UIScene) {
        gameController?.pauseGame()
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
        gameController?.pauseGame()
    }
}
