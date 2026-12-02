import AppKit
import Foundation

@MainActor
final class BackendClient: ObservableObject {
    @Published var tasks: [TaskInfo] = []
    @Published var telemetry: [String: TaskTelemetry] = [:]
    @Published var history: [HistoryEntry] = []
    @Published var isConnected: Bool = false
    @Published var backendError: String?

    @Published var selectedFilter: SidebarFilter = .all
    @Published var selectedTaskId: String?
    @Published var targetInput: String = ""
    @Published var connections: Int = 16
    @Published var searchText: String = ""

    private var serverProcess: Process?
    private var baseURL: URL?
    private var sseTask: Task<Void, Never>?

    func start() {
        guard serverProcess == nil else { return }
        guard let binaryURL = resolveGuiBinary() else {
            backendError = "Could not find paradl-gui backend binary."
            return
        }

        let proc = Process()
        proc.executableURL = binaryURL
        proc.arguments = ["--headless", "--port", "0"]

        let stderrPipe = Pipe()
        proc.standardError = stderrPipe
        proc.standardOutput = FileHandle.nullDevice

        stderrPipe.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let data = handle.availableData
            guard !data.isEmpty, let text = String(data: data, encoding: .utf8) else { return }
            for line in text.split(separator: "\n") {
                if let range = line.range(of: "http://127.0.0.1:") {
                    let urlStr = String(line[range.lowerBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                    if let url = URL(string: urlStr) {
                        Task { @MainActor [weak self] in
                            self?.connect(to: url)
                        }
                    }
                }
            }
        }

        do {
            try proc.run()
            serverProcess = proc
        } catch {
            backendError = "Failed to launch paradl-gui: \(error.localizedDescription)"
        }
    }

    func shutdown() {
        sseTask?.cancel()
        sseTask = nil
        if let proc = serverProcess, proc.isRunning {
            proc.terminate()
        }
        serverProcess = nil
    }

    private func resolveGuiBinary() -> URL? {
        if let execURL = Bundle.main.executableURL {
            let sibling = execURL.deletingLastPathComponent().appendingPathComponent("paradl-gui")
            if FileManager.default.isExecutableFile(atPath: sibling.path) {
                return sibling
            }
        }
        let homeLocal = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".local/bin/paradl-gui")
        if FileManager.default.isExecutableFile(atPath: homeLocal.path) {
            return homeLocal
        }
        let devRelease = URL(fileURLWithPath: "/Users/tawsifx/paradl/rust/target/release/paradl-gui")
        if FileManager.default.isExecutableFile(atPath: devRelease.path) {
            return devRelease
        }
        return nil
    }

    private func connect(to url: URL) {
        guard baseURL == nil else { return }
        baseURL = url
        sseTask = Task { [weak self] in
            await self?.streamEvents(from: url.appendingPathComponent("api/events"))
        }
        Task {
            await refreshHistory()
        }
    }

    private func streamEvents(from eventsURL: URL) async {
        while !Task.isCancelled {
            do {
                let (bytes, _) = try await URLSession.shared.bytes(from: eventsURL)
                isConnected = true
                backendError = nil
                for try await line in bytes.lines {
                    if Task.isCancelled { break }
                    guard line.hasPrefix("data:") else { continue }
                    let jsonStr = String(line.dropFirst(5)).trimmingCharacters(in: .whitespaces)
                    guard let data = jsonStr.data(using: .utf8),
                          let snapshot = try? JSONDecoder().decode(SseSnapshot.self, from: data)
                    else { continue }
                    self.tasks = snapshot.tasks
                    self.telemetry = snapshot.telemetry
                    updateDockBadge()
                }
            } catch {
                isConnected = false
                try? await Task.sleep(for: .milliseconds(750))
            }
        }
    }

    private func updateDockBadge() {
        let activeCount = tasks.filter { $0.status == "running" || $0.status == "queued" }.count
        NSApp.dockTile.badgeLabel = activeCount > 0 ? "\(activeCount)" : nil
    }

    func addDownload(target: String, connections: Int) async {
        guard let baseURL else { return }
        let trimmed = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }

        var req = URLRequest(url: baseURL.appendingPathComponent("tasks"))
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let body: [String: Any] = ["target": trimmed, "connections": connections]
        req.httpBody = try? JSONSerialization.data(withJSONObject: body)
        _ = try? await URLSession.shared.data(for: req)
    }

    func pauseTask(id: String) async {
        await postEmpty(path: "tasks/\(id)/pause")
    }

    func resumeTask(id: String) async {
        await postEmpty(path: "tasks/\(id)/resume")
    }

    func openFolder(id: String) async {
        await postEmpty(path: "api/tasks/\(id)/open")
    }

    func deleteTask(id: String) async {
        guard let baseURL else { return }
        var req = URLRequest(url: baseURL.appendingPathComponent("tasks/\(id)"))
        req.httpMethod = "DELETE"
        _ = try? await URLSession.shared.data(for: req)
    }

    func clearFinished() async {
        let finished = tasks.filter { $0.status == "completed" }
        for task in finished {
            await deleteTask(id: task.id)
        }
    }

    func refreshHistory() async {
        guard let baseURL else { return }
        let url = baseURL.appendingPathComponent("api/history")
        guard let (data, _) = try? await URLSession.shared.data(from: url),
              let decoded = try? JSONDecoder().decode(HistoryResponse.self, from: data)
        else { return }
        self.history = decoded.entries
    }

    private func postEmpty(path: String) async {
        guard let baseURL else { return }
        var req = URLRequest(url: baseURL.appendingPathComponent(path))
        req.httpMethod = "POST"
        _ = try? await URLSession.shared.data(for: req)
    }
}
