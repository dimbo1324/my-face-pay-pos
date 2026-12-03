import re
import subprocess

MAIN_GAIN = "3.5dB"
LOOP_GAIN = 0.13
LIMIT = 0.79
FADE_IN = 4
FADE_OUT = 5


class VideoTools:
    def __init__(self, ffmpeg):
        self.ffmpeg = ffmpeg

    def duration(self, path):
        probe = subprocess.run([self.ffmpeg, "-hide_banner", "-i", str(path)], capture_output=True, text=True)
        found = re.search(r"Duration: (\d+):(\d+):(\d+\.\d+)", probe.stderr)
        if found is None:
            raise RuntimeError(f"no duration in {path}")
        hours, minutes, seconds = found.groups()
        return int(hours) * 3600 + int(minutes) * 60 + float(seconds)

    def poster(self, video, png):
        self._run("-i", video, "-frames:v", "1", png)

    def gif(self, video, gif, fps=8, width=800, colors=96):
        graph = (f"fps={fps},scale={width}:-1:flags=lanczos,split[a][b];"
                 f"[a]palettegen=max_colors={colors}:stats_mode=diff[p];"
                 "[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle")
        self._run("-i", video, "-filter_complex", graph, gif)

    def walkthrough(self, raw, loop_wav, out):
        length = self.duration(raw)
        graph = (f"[0:a]aresample=48000,volume={MAIN_GAIN},asplit=2[main][sc];"
                 f"[1:a]volume={LOOP_GAIN},afade=t=in:d={FADE_IN},afade=t=out:st={length - FADE_OUT:.2f}:d={FADE_OUT}[bg0];"
                 "[bg0][sc]sidechaincompress=threshold=0.01:ratio=6:attack=40:release=1200[bg];"
                 f"[main][bg]amix=inputs=2:duration=first:normalize=0,alimiter=limit={LIMIT}[mix]")
        self._run("-i", raw, "-stream_loop", "-1", "-t", f"{length:.2f}", "-i", loop_wav, "-filter_complex", graph,
                  "-map", "0:v:0", "-map", "[mix]", "-c:v", "libx264", "-preset", "medium", "-crf", "20",
                  "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-movflags", "+faststart",
                  out)

    def _run(self, *args):
        subprocess.run([self.ffmpeg, "-y", "-loglevel", "error", *map(str, args)], check=True)
