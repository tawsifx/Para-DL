require "json"

class ParallelDl < Formula
  desc "High-Performance Multi-Channel Download Accelerator with Anti-Throttle Watchdog"
  homepage "https://github.com/tawsifx/Para-DL"
  url "https://github.com/tawsifx/Para-DL/archive/refs/tags/v1.1.0.tar.gz"
  sha256 "50cf515925463b07c488b2a3f3b9232961cb6b85b039095d64407a329752f136"
  license "MIT"
  head "https://github.com/tawsifx/Para-DL.git", branch: "main"

  # Pure-Rust stack: one native `paradl` binary (symlinked as `parallel-dl`)
  # plus the pure-Rust `yt-dlp-rs` worker binary for media routes. Zero Python
  # dependency anywhere.
  depends_on "rust" => :build
  depends_on "ffmpeg" => :recommended       # media routes only

  # Optional JavaScript runtime for YouTube challenge solving.
  depends_on "deno" => :recommended

  resource "yt-dlp-rs" do
    url "https://github.com/tawsifx/yt-dlp-rs.git", branch: "main"
  end

  def install
    # One native binary owns both `paradl` and `parallel-dl`.
    system "cargo", "build", "--release", "--features", "media", "--manifest-path", "rust/Cargo.toml", "--bin", "paradl"
    bin.install "rust/target/release/paradl" => "paradl"
    bin.install_symlink bin/"paradl" => "parallel-dl" unless (bin/"parallel-dl").exist?

    # Pure-Rust media worker package (`yt-dlp-rs`) installed alongside `paradl`
    # so it is auto-discovered with zero environment variables or Python.
    resource("yt-dlp-rs").stage do
      manifest = File.exist?("rust/app/Cargo.toml") ? "rust/app/Cargo.toml" : "Cargo.toml"
      system "cargo", "build", "--release", "--manifest-path", manifest, "--bin", "yt-dlp-rs"
      target_dir = File.dirname(manifest) == "." ? "target/release" : "#{File.dirname(manifest)}/target/release"
      bin.install "#{target_dir}/yt-dlp-rs" => "yt-dlp-rs"
    end
  end

  def caveats
    <<~EOS
      `paradl` and `parallel-dl` are the same native Rust binary. No Python is
      required anywhere.

      Media routes use the pure-Rust `yt-dlp-rs` worker installed at:
        #{bin}/yt-dlp-rs
      It is auto-discovered next to `paradl`; set PARADL_MEDIA_WORKER to
      override the worker binary path.
    EOS
  end

  test do
    assert_match "paradl", shell_output("#{bin}/paradl --version")
    assert_match "parallel-dl", shell_output("#{bin}/parallel-dl --version")
    assert_match "ready", shell_output("#{bin}/paradl doctor")

    worker = (bin/"yt-dlp-rs").to_s
    assert_path_exists worker
    request = {
      "protocol" => "paradl-media/1",
      "request_id" => "00000000-0000-4000-8000-000000000001",
      "op" => "claims",
      "target" => "https://example.com/video",
      "out_dir" => testpath.to_s,
      "options" => {},
    }
    output = shell_output("printf '%s\\n' '#{request.to_json}' | #{worker} --paradl-worker")
    frame = JSON.parse(output.lines.last)
    assert_equal "paradl-media/1", frame["protocol"]
    assert_equal "result", frame["frame"]
    assert_kind_of Hash, frame["versions"]
  end
end
