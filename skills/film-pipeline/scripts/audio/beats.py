#!/usr/bin/env python3
"""Tempo, beat grid, downbeats and drops of a music track, to cut picture on the beat.

usage: beats.py TRACK… [--bpm-range 70 180] [--json OUT.json] [--fps 25]

For each track prints: length, tempo (refined to 0.01 BPM on a constant grid, which generated and library
music usually has), where the beats attack (first beat), which beat of four is the downbeat (strongest low
end; an estimate), loudness per second, and drop candidates (the beats with the biggest, sharpest rise).
--json writes the beat and downbeat times so a timeline can snap its cuts to them; with --fps also in frames.

The phase comes from the attacks themselves: the amplitude envelope at 1 ms, its rises folded over every beat
period. The kick and bass decide when they pulse clearly; drumless music uses the band that pulses most
clearly (usually the transients over 2 kHz). Checked against the ANEP scores' documented edit points (drops,
final hits, pulses, downbeats on odd seconds): all within 33 ms; a click track with off-beat hats: within 3 ms.
"""
import argparse
import json

import librosa
import numpy as np
from scipy.signal import butter, sosfiltfilt

SR = 22050
HOP = 256


def grid_score(env, per, ph, dur):
    idx = (np.arange(ph, dur, per) / (HOP / SR)).astype(int)
    idx = idx[idx < len(env)]
    return float(env[idx].mean()) if len(idx) else 0.0


def fit_grid(env, bpm0, dur, lo, hi):
    """Best constant grid near the estimate: (bpm, phase, contrast) maximising onset strength on the beats.
    contrast = best phase score / mean over phases: how clearly this envelope pulses on one grid."""
    best = (-1.0, bpm0, 0.0)
    for bpm in np.arange(max(lo, bpm0 * 0.97), min(hi, bpm0 * 1.03), 0.01):
        per = 60.0 / bpm
        for ph in np.arange(0, per, 0.005):
            sc = grid_score(env, per, ph, dur)
            if sc > best[0]:
                best = (sc, float(bpm), float(ph))
    sc, bpm, ph = best
    per = 60.0 / bpm
    mean = np.mean([grid_score(env, per, q, dur) for q in np.arange(0, per, 0.005)]) or 1e-9
    return bpm, ph, sc / mean


def analyse(path, lo, hi):
    y, sr = librosa.load(path, sr=SR, mono=True)
    dur = len(y) / sr
    env = librosa.onset.onset_strength(y=y, sr=sr, hop_length=HOP)
    mel = librosa.feature.melspectrogram(y=y, sr=sr, hop_length=HOP, n_mels=64, fmax=8000)
    # kick and bass (mel bands under ~150 Hz): hi-hats and claps on the off-beats dominate the full-band
    # envelope and would put the grid half a beat out
    low = librosa.onset.onset_strength(S=librosa.power_to_db(mel[:6]), sr=sr, hop_length=HOP)
    tempo, _ = librosa.beat.beat_track(onset_envelope=env, sr=sr, hop_length=HOP, start_bpm=120)
    bpm0 = float(np.atleast_1d(tempo)[0])
    while bpm0 < lo:
        bpm0 *= 2
    while bpm0 > hi:
        bpm0 /= 2
    bpm_l, ph_l, c_l = fit_grid(low, bpm0, dur, lo, hi)
    bpm_f, ph_f, c_f = fit_grid(env, bpm0, dur, lo, hi)
    # the tempo comes from the onset envelopes; the low end when it pulses clearly (off-beat hi-hats and claps
    # dominate the full band and would double or shift it)
    bpm = bpm_l if c_l >= 1.5 else bpm_f
    per = 60.0 / bpm
    # the phase: where the beats attack. Each band's amplitude envelope at 1 ms, its rises folded over every beat
    # period (epoch folding): the folded rise peaks at the attack. Onset-strength frames are too coarse for this
    # and lag by tens of milliseconds. A clear kick or bass (low band, contrast >= 2) decides; without one
    # (drumless scores), the band that pulses most clearly does: the high band's plucks and transients on the
    # drumless ANEP scores. A click track with off-beat hats lands on its kicks within 3 ms.
    t_ms = np.arange(0, dur, 0.001)
    nb = int(round(per * 1000))

    def fold(sig):
        e = np.convolve(np.abs(sig), np.ones(int(sr * 0.004)) / int(sr * 0.004), "same")
        e_ms = np.interp(t_ms, np.arange(len(e)) / sr, e)
        rise = np.maximum(np.diff(e_ms, prepend=e_ms[0]), 0)
        f = np.bincount(((t_ms % per) / per * nb).astype(int) % nb, weights=rise, minlength=nb)
        f = np.convolve(np.r_[f[-3:], f, f[:3]], np.ones(7) / 7, "valid")
        return int(np.argmax(f)) / nb * per, float(f.max() / (f.mean() or 1e-9))

    low_sig = sosfiltfilt(butter(4, 150, "lowpass", fs=sr, output="sos"), y)
    bands = {"kick and bass": fold(low_sig), "full band": fold(y),
             "transients over 2 kHz": fold(sosfiltfilt(butter(4, 2000, "highpass", fs=sr, output="sos"), y))}
    source = "kick and bass" if bands["kick and bass"][1] >= 2 else max(("full band", "transients over 2 kHz"), key=lambda b: bands[b][1])
    phase = bands[source][0]
    beats = np.arange(phase, dur, per)
    # downbeat: low-end energy folded over a 4-beat bar (an estimate: check it against the music)
    lo_e = np.interp(t_ms, np.arange(len(low_sig)) / sr, np.abs(low_sig))
    bar = 4 * per
    k = int(np.argmax([lo_e[((t_ms - phase - i * per) % bar) < per * 0.25].mean() for i in range(4)]))
    downbeats = beats[k::4]
    # loudness: mean power per second; drop candidates are the beats with the biggest rise (the second after
    # the beat against the two seconds before it), so they land on the beat where the music hits
    def level(a, b):
        seg = y[max(int(a * sr), 0):min(int(b * sr), len(y))]
        return 10 * np.log10(float(np.mean(seg ** 2)) + 1e-12)
    per_s = [round(level(i, i + 1), 1) for i in range(int(dur))]
    rises = sorted(((level(b, b + 1) - level(b - 2, b), float(b)) for b in beats if 2 <= b <= dur - 1), reverse=True)
    # each region's drop is the nearby beat with the sharpest jump (a quarter second after against before)
    jump = lambda b: level(b, b + 0.25) - level(b - 0.25, b)
    drops, seen = [], []
    for gain, t in rises:
        if all(abs(t - s) > 2 for s in seen):
            near = [b for b in beats if abs(b - t) <= 1.01]
            hit = max(near, key=jump) if near else t
            drops.append({"time": round(float(hit), 3), "rise_db": round(gain, 1)})
            seen.append(t)
        if len(drops) == 5:
            break
    return {"file": path, "duration": round(dur, 3), "bpm": round(bpm, 2), "beat": round(per, 4),
            "first_beat": round(float(phase), 3), "grid_from": source, "downbeat_offset": k,
            "beats": [round(float(b), 3) for b in beats], "downbeats": [round(float(b), 3) for b in downbeats],
            "rms_per_second": per_s, "drops": drops}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tracks", nargs="+")
    ap.add_argument("--bpm-range", nargs=2, type=float, default=(70, 180))
    ap.add_argument("--fps", type=float, help="also give beat and downbeat positions in frames")
    ap.add_argument("--json", help="write the analysis (one object per track) to this file")
    a = ap.parse_args()
    out = []
    for t in a.tracks:
        r = analyse(t, *a.bpm_range)
        if a.fps:
            r["fps"] = a.fps
            r["beat_frames"] = [round(b * a.fps) for b in r["beats"]]
            r["downbeat_frames"] = [round(b * a.fps) for b in r["downbeats"]]
        out.append(r)
        print(f"{t}: {r['duration']} s · {r['bpm']} BPM (beat {r['beat']} s, grid from the {r['grid_from']}) · first beat {r['first_beat']} s · "
              f"downbeat = beat {r['downbeat_offset'] + 1} of 4 → bars at {', '.join(f'{x:.2f}' for x in r['downbeats'][:4])} …")
        print("  dB per second:", " ".join(f"{v:.0f}" for v in r["rms_per_second"]))
        print("  drop candidates:", ", ".join(f"{d['time']} s (+{d['rise_db']} dB)" for d in r["drops"]))
    if a.json:
        with open(a.json, "w") as f:
            json.dump(out if len(out) > 1 else out[0], f, indent=1)


if __name__ == "__main__":
    main()
