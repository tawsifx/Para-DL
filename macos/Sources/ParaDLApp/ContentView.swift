import SwiftUI

struct ContentView: View {
    @ObservedObject var client: BackendClient

    private var filteredTasks: [TaskInfo] {
        let byFilter = client.tasks.filter { task in
            switch client.selectedFilter {
            case .all: return true
            case .active: return task.status == "running" || task.status == "queued"
            case .paused: return task.status == "paused"
            case .completed: return task.status == "completed"
            case .failed: return task.status == "failed"
            case .history: return false
            }
        }
        guard !client.searchText.trimmingCharacters(in: .whitespaces).isEmpty else {
            return byFilter
        }
        let q = client.searchText.lowercased()
        return byFilter.filter {
            $0.displayName.lowercased().contains(q)
                || $0.target.lowercased().contains(q)
                || $0.targetType.lowercased().contains(q)
        }
    }

    private var selectedTask: TaskInfo? {
        guard let selectedTaskId = client.selectedTaskId else { return nil }
        return client.tasks.first { $0.id == selectedTaskId }
    }

    var body: some View {
        ZStack {
            GhibliSkyBackdrop()

            NavigationSplitView {
                VStack(spacing: 0) {
                    HStack(spacing: 10) {
                        GhibliBrandEmblem(size: 30)
                        VStack(alignment: .leading, spacing: 1) {
                            Text("paraDL")
                                .font(.headline.weight(.bold))
                                .foregroundStyle(GhibliPalette.cedar)
                            Text("16-Channel Studio")
                                .font(.caption2)
                                .foregroundStyle(GhibliPalette.mutedSage)
                        }
                        Spacer()
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 12)

                    List(SidebarFilter.allCases, selection: $client.selectedFilter) { filter in
                        HStack(spacing: 8) {
                            Image(systemName: filter.symbolName)
                                .foregroundStyle(
                                    client.selectedFilter == filter
                                        ? GhibliPalette.leafSoft
                                        : GhibliPalette.mutedSage
                                )
                            Text(filter.rawValue)
                                .foregroundStyle(GhibliPalette.forestInk)
                            Spacer()
                            Text("\(count(for: filter))")
                                .font(.caption.monospacedDigit())
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(GhibliPalette.mist.opacity(0.9))
                                .clipShape(Capsule())
                                .foregroundStyle(GhibliPalette.mutedSage)
                        }
                        .listRowBackground(
                            client.selectedFilter == filter
                                ? RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .fill(GhibliPalette.cedarDeep.opacity(0.85))
                                : nil
                        )
                        .tag(filter)
                    }
                    .scrollContentBackground(.hidden)
                    .tint(GhibliPalette.cedarDeep)
                }
                .background(GhibliPalette.sidebarBg.opacity(0.84))
                .navigationSplitViewColumnWidth(min: 205, ideal: 228, max: 270)
                .safeAreaInset(edge: .bottom) {
                    HStack(spacing: 7) {
                        Circle()
                            .fill(client.isConnected ? GhibliPalette.leaf : GhibliPalette.amber)
                            .frame(width: 8, height: 8)
                        Text(client.isConnected ? "Engine Ready" : "Waking Engine…")
                            .font(.caption.weight(.medium))
                            .foregroundStyle(GhibliPalette.mutedSage)
                        Spacer()
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(GhibliPalette.mist.opacity(0.85))
                }
            } detail: {
                VStack(spacing: 12) {
                    if let err = client.backendError {
                        HStack(spacing: 8) {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .foregroundStyle(GhibliPalette.terracotta)
                            Text(err)
                                .font(.callout)
                                .foregroundStyle(GhibliPalette.forestInk)
                            Spacer()
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(Color.red.opacity(0.08))
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .stroke(Color.red.opacity(0.25), lineWidth: 1)
                        )
                    }

                    Group {
                        if client.selectedFilter == .history {
                            historyCard
                        } else {
                            transferCard
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(GhibliPalette.paper.opacity(0.88))
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .stroke(GhibliPalette.border.opacity(0.9), lineWidth: 1)
                    )
                    .shadow(color: GhibliPalette.forestInk.opacity(0.08), radius: 16, y: 8)
                }
                .padding(14)
                .inspector(isPresented: .constant(selectedTask != nil && client.selectedFilter != .history)) {
                    if let task = selectedTask {
                        TaskInspectorView(
                            task: task,
                            telemetry: client.telemetry[task.id]
                        )
                        .inspectorColumnWidth(min: 250, ideal: 280, max: 330)
                    }
                }
            }
            .toolbarBackground(GhibliPalette.sidebarBg.opacity(0.94), for: .windowToolbar)
            .toolbarBackground(.visible, for: .windowToolbar)
        }
        .searchable(text: $client.searchText, prompt: "Filter transfers, routes, or URLs")
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                TextField("Paste URL, hf:repo, ipsw:device, pip:pkg, brew:formula…", text: $client.targetInput)
                    .textFieldStyle(.roundedBorder)
                    .frame(minWidth: 270, idealWidth: 350)
                    .onSubmit { submitDownload() }

                Picker("Channels", selection: $client.connections) {
                    Text("16 ch").tag(16)
                    Text("8 ch").tag(8)
                    Text("4 ch").tag(4)
                    Text("1 ch").tag(1)
                }
                .frame(width: 82)

                Button(action: submitDownload) {
                    Label("Download", systemImage: "arrow.down.circle.fill")
                }
                .buttonStyle(.borderedProminent)
                .tint(GhibliPalette.cedar)
                .disabled(client.targetInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }

            ToolbarItemGroup(placement: .automatic) {
                Button {
                    guard let id = client.selectedTaskId else { return }
                    Task { await client.resumeTask(id: id) }
                } label: {
                    Label("Resume", systemImage: "play.fill")
                }
                .disabled(selectedTask == nil)

                Button {
                    guard let id = client.selectedTaskId else { return }
                    Task { await client.pauseTask(id: id) }
                } label: {
                    Label("Pause", systemImage: "pause.fill")
                }
                .disabled(selectedTask == nil)

                Button {
                    guard let id = client.selectedTaskId else { return }
                    Task { await client.openFolder(id: id) }
                } label: {
                    Label("Reveal in Finder", systemImage: "folder")
                }
                .disabled(selectedTask == nil)

                Button(role: .destructive) {
                    guard let id = client.selectedTaskId else { return }
                    client.selectedTaskId = nil
                    Task { await client.deleteTask(id: id) }
                } label: {
                    Label("Delete", systemImage: "trash")
                }
                .disabled(selectedTask == nil)

                Button {
                    Task { await client.clearFinished() }
                } label: {
                    Label("Clear Finished", systemImage: "sparkles")
                }
            }
        }
        .onChange(of: client.selectedFilter) { _, next in
            if next == .history {
                Task { await client.refreshHistory() }
            }
        }
    }

    @ViewBuilder
    private var transferCard: some View {
        if filteredTasks.isEmpty {
            VStack(spacing: 14) {
                GhibliBrandEmblem(size: 48)
                Text("The Meadow is Quiet")
                    .font(.title2.weight(.bold))
                    .foregroundStyle(GhibliPalette.forestInk)
                Text("Paste any HTTP(S) URL, Hugging Face model, Apple IPSW, pip/brew package, or media link above to launch a 16-channel transfer.")
                    .font(.callout)
                    .foregroundStyle(GhibliPalette.mutedSage)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 440)

                HStack(spacing: 8) {
                    routeChip("brew:wget")
                    routeChip("pip:fastapi")
                    routeChip("hf:TheBloke/Llama-2-7B-GGUF")
                    routeChip("ipsw:iPhone 16 Pro")
                }
                .padding(.top, 4)
            }
            .padding(28)
        } else {
            Table(filteredTasks, selection: $client.selectedTaskId) {
                TableColumn("Name / Target") { task in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(task.displayName)
                            .fontWeight(.semibold)
                            .foregroundStyle(GhibliPalette.forestInk)
                            .lineLimit(1)
                        Text(task.target)
                            .font(.caption)
                            .foregroundStyle(GhibliPalette.mutedSage)
                            .lineLimit(1)
                    }
                }
                .width(min: 180, ideal: 240)

                TableColumn("Route") { task in
                    Text(task.targetType.uppercased())
                        .font(.caption2.monospaced().weight(.semibold))
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(GhibliPalette.mist)
                        .foregroundStyle(GhibliPalette.cedar)
                        .clipShape(Capsule())
                }
                .width(min: 72, ideal: 88, max: 110)

                TableColumn("Size") { task in
                    let total = task.totalBytes.map(formatBytes) ?? "—"
                    Text("\(formatBytes(task.bytesDownloaded)) / \(total)")
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(GhibliPalette.forestInk)
                }
                .width(min: 110, ideal: 140)

                TableColumn("16-Channel Progress") { task in
                    SixteenChannelMeter(
                        fraction: task.progressFraction,
                        isActive: task.status == "running"
                    )
                }
                .width(min: 120, ideal: 155)

                TableColumn("Speed") { task in
                    Text(formatSpeed(task.speedBps))
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(GhibliPalette.mutedSage)
                }
                .width(min: 75, ideal: 95)

                TableColumn("Status") { task in
                    Text(task.status.capitalized)
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(statusColor(task.status).opacity(0.14))
                        .foregroundStyle(statusColor(task.status))
                        .clipShape(Capsule())
                }
                .width(min: 80, ideal: 96)
            }
            .scrollContentBackground(.hidden)
        }
    }

    @ViewBuilder
    private var historyCard: some View {
        let filteredHistory = client.history.filter { entry in
            guard !client.searchText.trimmingCharacters(in: .whitespaces).isEmpty else { return true }
            let q = client.searchText.lowercased()
            return entry.target.lowercased().contains(q)
                || entry.filePath.lowercased().contains(q)
                || entry.targetType.lowercased().contains(q)
        }
        if filteredHistory.isEmpty {
            VStack(spacing: 12) {
                Image(systemName: "clock.arrow.circlepath")
                    .font(.system(size: 36))
                    .foregroundStyle(GhibliPalette.cedar.opacity(0.75))
                Text("No History Recorded")
                    .font(.title3.weight(.bold))
                    .foregroundStyle(GhibliPalette.forestInk)
                Text("Completed transfers logged in SQLite will appear here.")
                    .font(.callout)
                    .foregroundStyle(GhibliPalette.mutedSage)
            }
            .padding(28)
        } else {
            Table(filteredHistory) {
                TableColumn("Target") { entry in
                    Text(entry.target)
                        .foregroundStyle(GhibliPalette.forestInk)
                        .lineLimit(1)
                }
                TableColumn("Route") { entry in
                    Text(entry.targetType.uppercased())
                        .font(.caption2.monospaced().weight(.semibold))
                        .foregroundStyle(GhibliPalette.cedar)
                }
                .width(85)
                TableColumn("Size") { entry in
                    Text(formatBytes(entry.bytesDownloaded))
                        .font(.callout.monospacedDigit())
                }
                .width(100)
                TableColumn("Outcome") { entry in
                    Text(entry.success ? "Completed" : "Failed")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(entry.success ? GhibliPalette.cedar : GhibliPalette.terracotta)
                }
                .width(90)
            }
            .scrollContentBackground(.hidden)
        }
    }

    private func routeChip(_ sample: String) -> some View {
        Button {
            client.targetInput = sample
        } label: {
            Text(sample)
                .font(.caption.monospaced())
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(GhibliPalette.mist)
                .foregroundStyle(GhibliPalette.cedar)
                .clipShape(Capsule())
                .overlay(
                    Capsule().stroke(GhibliPalette.border, lineWidth: 0.75)
                )
        }
        .buttonStyle(.plain)
    }

    private func submitDownload() {
        let target = client.targetInput
        let conns = client.connections
        client.targetInput = ""
        Task { await client.addDownload(target: target, connections: conns) }
    }

    private func count(for filter: SidebarFilter) -> Int {
        switch filter {
        case .all: return client.tasks.count
        case .active: return client.tasks.filter { $0.status == "running" || $0.status == "queued" }.count
        case .paused: return client.tasks.filter { $0.status == "paused" }.count
        case .completed: return client.tasks.filter { $0.status == "completed" }.count
        case .failed: return client.tasks.filter { $0.status == "failed" }.count
        case .history: return client.history.count
        }
    }

    private func statusColor(_ status: String) -> Color {
        switch status {
        case "completed": return GhibliPalette.cedar
        case "failed": return GhibliPalette.terracotta
        case "paused": return GhibliPalette.amber
        case "running": return GhibliPalette.leaf
        default: return GhibliPalette.mutedSage
        }
    }
}

private struct TaskInspectorView: View {
    let task: TaskInfo
    let telemetry: TaskTelemetry?

    var body: some View {
        Form {
            Section("Transfer") {
                LabeledContent("File", value: task.displayName)
                LabeledContent("Route", value: task.targetType.uppercased())
                LabeledContent("Status", value: task.status.capitalized)
                LabeledContent("Output", value: task.outDir)
                if let error = task.error, !error.isEmpty {
                    Text(error)
                        .font(.caption)
                        .foregroundStyle(GhibliPalette.terracotta)
                }
            }

            Section("16-Channel Watchdog") {
                SixteenChannelMeter(
                    fraction: task.progressFraction,
                    isActive: task.status == "running"
                )
                LabeledContent("Active Channels", value: "\(telemetry?.activeConnections ?? task.connections)")
                LabeledContent("Watchdog State", value: (telemetry?.watchdogState ?? "locked").uppercased())
                LabeledContent("Socket Cycles", value: "\(telemetry?.watchdogCycles ?? 0)")
                if let eta = telemetry?.eta, !eta.isEmpty {
                    LabeledContent("ETA", value: eta)
                }
                if let reason = telemetry?.watchdogReason, !reason.isEmpty {
                    Text(reason)
                        .font(.caption)
                        .foregroundStyle(GhibliPalette.mutedSage)
                }
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
        .background(GhibliPalette.paper.opacity(0.72))
        .navigationTitle("Inspector")
    }
}
