package com.lifespansoftware.songlight;

/** Runs the app's real connection code against the PC's real connector. See android/test.sh. */
public final class LinkTest {
    static void check(boolean ok, String what) {
        System.out.println((ok ? "ok    " : "FAIL  ") + what);
        if (!ok) System.exit(1);
    }

    public static void main(String[] a) throws Exception {
        String code = a[0], id = Crypto.hex(Crypto.random(16));
        Link.Pc pc = null;
        for (Link.Pc p : Link.find(1500, "127.0.0.1")) pc = p;
        check(pc != null && !pc.name.isEmpty(), "finds the PC on the network");
        if (code.equals("BOX")) {
            check(pc.page.equals("http://127.0.0.1:8080/"), "finds a box's setup page");
            return;
        }
        check(pc.page.isEmpty(), "a PC has no setup page");
        String wrong = code.equals("000000") ? "000001" : "000000";
        try {
            Link.pair("127.0.0.1", Link.PORT, id, wrong);
            check(false, "refuses a wrong code");
        } catch (Link.Problem e) {
            check(e.getMessage().contains("isn't right"), "refuses a wrong code");
        }
        Link.Pairing p = Link.pair("127.0.0.1", Link.PORT, id, code);
        check(p.pc.id.equals(pc.id) && p.key.length == 32, "pairs with the right code");
        try {
            Link.open("127.0.0.1", Link.PORT, Crypto.hex(Crypto.random(16)), p.key);
            check(false, "an unknown phone is refused");
        } catch (Link.Problem e) {
            check(e.forgotten, "an unknown phone is refused");
        }
        try (Link l = Link.open("127.0.0.1", Link.PORT, id, p.key)) {
            l.send("{\"t\":\"hi\",\"name\":\"Java phone\"}");
            check(l.receive().contains("\"t\":\"state\""), "gets the state of the lights");
            l.send("{\"t\":\"set\",\"mode\":\"Colour\",\"colour\":[9,8,7],\"brightness\":0.5}");
            check(until(l, "[9,8,7]"), "changes the colour");
            l.send("{\"t\":\"set\",\"volume\":0.25,\"delay\":180}");
            check(until(l, "\"delay\":180"), "sets the timing");
            check(until(l, "\"volume\":0.25"), "sets the DJ's volume");
            l.send("{\"t\":\"song\",\"title\":\"Caf\u00e9\",\"artist\":\"A\",\"player\":\"Spotify\",\"playing\":true}");
            check(until(l, "Spotify on Java phone"), "shares a song");

            // Ten seconds of a 120 BPM kick drum through the same filter the microphone uses.
            StringBuilder v = new StringBuilder();
            Envelope e = new Envelope((low, all) -> v.append(v.length() == 0 ? "" : ",").append('[').append(low).append(',').append(all).append(']'));
            short[] s = new short[Envelope.RATE];
            int done = 0;
            for (int sec = 0; sec < 10; sec++) {
                for (int i = 0; i < s.length; i++, done++) {
                    double k = (done % (Envelope.RATE / 2)) / (double) Envelope.RATE;
                    s[i] = (short) (Math.exp(-k * 18) * Math.sin(6.283 * 55 * k) * 20000);
                }
                e.push(s, s.length);
                l.send("{\"t\":\"beat\",\"v\":[" + v + "]}");
                v.setLength(0);
            }
            Thread.sleep(1200);
        }
    }

    static boolean until(Link l, String text) throws Exception {
        for (int i = 0; i < 20; i++) if (l.receive().contains(text)) return true;
        return false;
    }
}
