import Foundation

struct TaskInfo: Identifiable, Codable, Hashable {
    let id: String
    let target: String
    let targetType: String
    let status: String
    let outDir: String
    let filename: String?
    let connections: Int
    let priority: Int
    let bytesDownloaded: Int64
    let totalBytes: Int64?
    let speedBps: Double
    let filePath: String?
    let error: String?

    enum CodingKeys: String, CodingKey {
        case id, target, status, filename, connections, priority, error
        case targetType = "target_type"
        case outDir = "out_dir"
        case bytesDownloaded = "bytes_downloaded"
        case totalBytes = "total_bytes"
        case speedBps = "speed_bps"
        case filePath = "file_path"
    }

    var displayName: String {
        if let filePath, !filePath.isEmpty {
            return URL(fileURLWithPath: filePath).lastPathComponent
        }
        if let filename, !filename.isEmpty {
            return filename
        }
        return URL(string: target)?.lastPathComponent.nilIfEmpty ?? target
    }

    var progressFraction: Double {
        if status == "completed" { return 1.0 }
        guard let total = totalBytes, total > 0 else { return 0.0 }
        return min(max(Double(bytesDownloaded) / Double(total), 0.0), 1.0)
    }
}

struct TaskTelemetry: Codable, Hashable {
    let watchdogCycles: Int
    let watchdogState: String
    let watchdogReason: String
    let activeConnections: Int
    let pct: Double
    let eta: String?

    enum CodingKeys: String, CodingKey {
        case pct, eta
        case watchdogCycles = "watchdog_cycles"
        case watchdogState = "watchdog_state"
        case watchdogReason = "watchdog_reason"
        case activeConnections = "active_connections"
    }
}

struct SseSnapshot: Codable {
    let tasks: [TaskInfo]
    let telemetry: [String: TaskTelemetry]
}

struct HistoryEntry: Identifiable, Codable, Hashable {
    let rowId: Int64?
    let target: String
    let targetType: String
    let filePath: String
    let bytesDownloaded: Int64
    let success: Bool

    enum CodingKeys: String, CodingKey {
        case target, success
        case rowId = "id"
        case targetType = "target_type"
        case filePath = "file_path"
        case bytesDownloaded = "bytes_downloaded"
    }

    var id: String {
        "\(rowId ?? 0)-\(target)-\(filePath)"
    }
}

struct HistoryResponse: Codable {
    let entries: [HistoryEntry]
    let count: Int
}

enum SidebarFilter: String, CaseIterable, Identifiable {
    case all = "All Downloads"
    case active = "Active"
    case paused = "Paused"
    case completed = "Finished"
    case failed = "Failed"
    case history = "SQLite History"

    var id: String { rawValue }

    var symbolName: String {
        switch self {
        case .all: return "tray.full"
        case .active: return "arrow.down.circle"
        case .paused: return "pause.circle"
        case .completed: return "checkmark.circle"
        case .failed: return "exclamationmark.triangle"
        case .history: return "clock.arrow.circlepath"
        }
    }
}

private extension String {
    var nilIfEmpty: String? {
        isEmpty ? nil : self
    }
}

func formatBytes(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: max(0, bytes), countStyle: .file)
}

func formatSpeed(_ bps: Double) -> String {
    guard bps > 0 else { return "0 B/s" }
    return "\(ByteCountFormatter.string(fromByteCount: Int64(bps), countStyle: .file))/s"
}
