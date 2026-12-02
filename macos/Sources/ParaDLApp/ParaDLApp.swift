import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    var onTerminate: (() -> Void)?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        if let logo = loadBrandLogo() {
            NSApp.applicationIconImage = logo
        }
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_ notification: Notification) {
        onTerminate?()
    }
}

@main
struct ParaDLApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    private let client = BackendClient()

    var body: some Scene {
        WindowGroup("paraDL") {
            ContentView(client: client)
                .frame(minWidth: 920, minHeight: 560)
                .preferredColorScheme(.dark)
                .onAppear {
                    let c = client
                    appDelegate.onTerminate = {
                        Task { @MainActor in
                            c.shutdown()
                        }
                    }
                    client.start()
                }
        }
        .defaultSize(width: 1060, height: 640)
    }
}
