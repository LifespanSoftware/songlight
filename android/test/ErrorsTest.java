package com.lifespansoftware.songlight;

import java.io.File;
import java.nio.file.Files;

/** Checks the list of errors. See android/test.sh. */
public final class ErrorsTest {
    static void check(boolean ok, String what) {
        System.out.println((ok ? "ok    " : "FAIL  ") + what);
        if (!ok) System.exit(1);
    }

    static void clean(String from, String to) {
        String got = Errors.clean(from, "Sam-PC");
        check(got.equals(to), from + " becomes " + to + (got.equals(to) ? "" : ", not " + got));
    }

    public static void main(String[] a) throws Exception {
        clean("failed to connect to /192.168.1.5 (port 47811) from /fe80::1%wlan0 after 4000ms", "failed to connect to [address] (port 47811) from [address] after 4000ms");
        clean("Can't reach sam-pc. Not Sam-PCs", "Can't reach [name]. Not Sam-PCs");
        clean("see https://a.example/x?key=1 or me@example.com", "see [address] or [email]");
        clean("key 0a1b2c3d4e5f60718293a4b5 end", "key [code] end");
        clean("At 12:34:56 it\n stopped at Hub.java:120", "At 12:34:56 it stopped at Hub.java:120");
        File folder = Files.createTempDirectory("songlight").toFile();
        Errors.start(folder);
        check(Errors.report("1.2.3", "Android 15", "", "").endsWith("\n\nNo errors"), "says when there are none");
        for (int i = 0; i < 3; i++) Errors.note("Music", "It stopped", "");
        String r = Errors.report("1.2.3", "Android 15", " A\nB ", "me@example.com");
        check(r.matches("SongLight error report\nVersion: 1.2.3\nSystem: Android 15\nWhat happened: A B\nReply to: me@example.com\n\n"
                + "\\d{4}-\\d\\d-\\d\\d \\d\\d:\\d\\d:\\d\\d error \\[Music] It stopped \\(3 times\\)"), "counts the same error, and adds what was typed");
        for (int i = 0; i < 400; i++) Errors.note("Music", i + " " + "long ".repeat(70), "");
        r = Errors.report("1.2.3", "Android 15", "", "");
        check(Errors.count() == 150 && r.length() < 20000 && r.contains("] 399 long"), "keeps the newest");
        check(Files.readAllLines(new File(folder, "errors.log").toPath()).size() == 150, "is kept in a file");
        Errors.clear();
        Thread t = new Thread(() -> { throw new IllegalStateException("Oh no"); });
        t.start();
        t.join();
        check(Errors.report("", "", "", "").contains(" crash [Crash] IllegalStateException: Oh no at ErrorsTest.java:"), "writes down a crash");
    }
}
