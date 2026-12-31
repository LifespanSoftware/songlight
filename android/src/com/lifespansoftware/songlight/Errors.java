package com.lifespansoftware.songlight;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.TimeZone;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Keeps a list of what went wrong, for the person to send if they choose to. Nothing leaves the
 * phone by itself. What's private is taken out before it's written down. See src/report.rs.
 */
final class Errors {
    private static final int MOST = 150;
    private static final int LONGEST = 19000;
    private static final Pattern TIMES = Pattern.compile("(?s)(.*) \\((\\d{1,9}) times\\)");
    private static final String[][] HIDE = {
            {"(?i)https?://\\S+", "[address]"},
            {"[\\w.+-]+@[\\w-]+(\\.[\\w-]+)+", "[email]"},
            {"/?\\b\\d{1,3}(\\.\\d{1,3}){3}\\b(:\\d+)?", "[address]"},
            {"(?i)/?(?<![\\w:])([0-9a-f]{1,4}(:[0-9a-f]{0,4}){3,7}|[0-9a-f]{0,4}::[0-9a-f:]*[0-9a-f])(%\\w+)?", "[address]"},
            {"(?=[A-Za-z]*\\d)(?=\\d*[A-Za-z])[A-Za-z0-9]{20,}", "[code]"},
    };
    private static File file;
    private static List<String> lines;

    private Errors() {}

    /** Reads the list, and writes down crashes from now on. */
    static synchronized void start(File folder) {
        if (file != null) return;
        file = new File(folder, "errors.log");
        lines = new ArrayList<>();
        try {
            if (file.exists()) {
                for (String l : Files.readAllLines(file.toPath(), StandardCharsets.UTF_8)) if (!l.isEmpty()) lines.add(l);
            }
        } catch (IOException | RuntimeException e) {
            // It can't be read, so it starts again.
        }
        Thread.UncaughtExceptionHandler usual = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            add("crash", "Crash", describe(e), "");
            if (usual != null) usual.uncaughtException(t, e);
        });
    }

    /** What went wrong, and where in this app. */
    static String describe(Throwable e) {
        Throwable first = e;
        while (first.getCause() != null && first.getCause() != first) first = first.getCause();
        String at = "";
        for (StackTraceElement s : first.getStackTrace()) {
            if (s.getClassName().startsWith("com.lifespansoftware.")) {
                at = " at " + s.getFileName() + ":" + s.getLineNumber();
                break;
            }
        }
        return first.getClass().getSimpleName() + (first.getMessage() == null ? "" : ": " + first.getMessage()) + at;
    }

    /** `name` is taken out too: the PC's name may be someone's own. */
    static void note(String place, String what, String name) {
        add("error", place, what, name);
    }

    private static synchronized void add(String kind, String place, String what, String name) {
        if (file == null) return;
        String now = " " + kind + " [" + place + "] " + clean(what, name);
        // The same again only counts up, so one fault can't push the others out.
        for (int i = lines.size() - 1; i >= Math.max(0, lines.size() - 20); i--) {
            String l = lines.get(i);
            Matcher m = TIMES.matcher(l);
            boolean counted = m.matches();
            String same = counted ? m.group(1) : l;
            if (same.length() > 19 && same.substring(19).equals(now)) {
                lines.set(i, same + " (" + (counted ? Integer.parseInt(m.group(2)) + 1 : 2) + " times)");
                write();
                return;
            }
        }
        SimpleDateFormat f = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT);
        f.setTimeZone(TimeZone.getTimeZone("UTC"));
        lines.add(f.format(new Date()) + now);
        while (lines.size() > MOST) lines.remove(0);
        write();
    }

    private static void write() {
        try {
            Files.write(file.toPath(), lines, StandardCharsets.UTF_8);
        } catch (IOException e) {
            // Nowhere left to write it.
        }
    }

    static synchronized int count() {
        return lines == null ? 0 : lines.size();
    }

    static synchronized void clear() {
        lines.clear();
        write();
    }

    static String clean(String text, String name) {
        text = text.replaceAll("\\s+", " ").trim();
        if (name.length() > 2) text = text.replaceAll("(?iu)(?<![\\p{L}\\p{N}])" + Pattern.quote(name) + "(?![\\p{L}\\p{N}])", "[name]");
        for (String[] h : HIDE) text = text.replaceAll(h[0], h[1]);
        return text.length() > 400 ? text.substring(0, 400) : text;
    }

    /** The report, just as it would be sent. */
    static synchronized String report(String version, String system, String doing, String reply) {
        StringBuilder b = new StringBuilder("SongLight error report\nVersion: " + version + "\nSystem: " + system + "\n");
        doing = doing.replaceAll("\\s+", " ").trim();
        reply = reply.replaceAll("\\s+", " ").trim();
        if (!doing.isEmpty()) b.append("What happened: ").append(doing).append('\n');
        if (!reply.isEmpty()) b.append("Reply to: ").append(reply).append('\n');
        if (count() == 0) return b.append("\nNo errors").toString();
        int room = LONGEST - b.toString().getBytes(StandardCharsets.UTF_8).length, from = lines.size();
        while (from > 0) {
            room -= lines.get(from - 1).getBytes(StandardCharsets.UTF_8).length + 1;
            if (room < 0) break;
            from--;
        }
        return b.append('\n').append(String.join("\n", lines.subList(from, lines.size()))).toString();
    }
}
