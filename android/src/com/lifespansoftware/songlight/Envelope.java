package com.lifespansoftware.songlight;

/**
 * Turns microphone sound into two numbers for each hundredth of a second: how loud the
 * bass is and how loud everything is. Only these leave the phone. The filter matches
 * Detector in src/audio.rs.
 */
final class Envelope {
    static final int RATE = 16000;
    private static final int HOP = RATE / 100;
    private static final float A = 1f - (float) Math.exp(-2 * Math.PI * 140 / RATE);

    interface Out {
        void hop(float low, float all);
    }

    private final Out out;
    private float low1, low2, sumLow, sumAll;
    private int n;

    Envelope(Out out) {
        this.out = out;
    }

    void push(short[] sound, int count) {
        for (int i = 0; i < count; i++) {
            float s = sound[i] / 32768f;
            low1 += (s - low1) * A;
            low2 += (low1 - low2) * A;
            sumLow += low2 * low2;
            sumAll += s * s;
            if (++n == HOP) {
                out.hop((float) Math.sqrt(sumLow / HOP), (float) Math.sqrt(sumAll / HOP));
                n = 0;
                sumLow = sumAll = 0;
            }
        }
    }
}
