import AppKit

// Launch Services delivers custom URLs as Apple events rather than argv.
final class Launch: NSObject, NSApplicationDelegate {
    private var started = false

    func application(_ application: NSApplication, open urls: [URL]) {
        guard let url = urls.first, url.scheme == "firstcontact" else { return }
        launch(["--join-url", url.absoluteString])
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            if !self.started { self.launch(["--lobby"]) }
        }
    }

    func launch(_ arguments: [String]) {
        guard !started else { return }
        started = true
        let folder = Bundle.main.bundleURL.deletingLastPathComponent()
        let game = Process()
        game.executableURL = folder.appendingPathComponent("first-contact")
        game.currentDirectoryURL = folder
        game.arguments = arguments
        do {
            try game.run()
        } catch {
            let alert = NSAlert()
            alert.messageText = "Could not open First Contact"
            alert.informativeText = "Keep First Contact.app, first-contact and assets together in the extracted folder."
            alert.runModal()
        }
        NSApp.terminate(nil)
    }
}

let app = NSApplication.shared
let launch = Launch()
app.delegate = launch
app.run()
