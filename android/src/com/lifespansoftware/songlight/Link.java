package com.lifespansoftware.songlight;

import java.io.Closeable;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** A connection to SongLight on a PC: finding it, pairing with it and talking to it. Blocking, so never call it on the main thread. */
final class Link implements Closeable {
    static final int PORT = 47811;
    private static final int LARGEST = 256 * 1024;

    /** A PC that answered, or one the phone is paired with. */
    static final class Pc {
        final String id, name, host;
        final int port;
        /** Where a SongLight Box has its setup page. Empty for a PC, which shows codes itself. */
        String page = "";

        Pc(String id, String name, String host, int port) {
            this.id = id;
            this.name = name;
            this.host = host;
            this.port = port;
        }
    }

    /** Something to tell the person. */
    static final class Problem extends IOException {
        /** The PC no longer knows this phone. */
        final boolean forgotten;

        Problem(String text, boolean forgotten) {
            super(text);
            this.forgotten = forgotten;
        }
    }

    private final Socket socket;
    private final DataInputStream in;
    private final DataOutputStream out;
    private Crypto.Channel toPc, fromPc;

    private Link(String host, int port) throws IOException {
        socket = new Socket();
        try {
            socket.connect(new InetSocketAddress(host, port), 4000);
            socket.setTcpNoDelay(true);
            socket.setSoTimeout(8000);
            in = new DataInputStream(socket.getInputStream());
            out = new DataOutputStream(socket.getOutputStream());
        } catch (IOException e) {
            socket.close();
            throw e;
        }
    }

    private void write(byte[] b) throws IOException {
        byte[] all = new byte[b.length + 4];
        java.nio.ByteBuffer.wrap(all).putInt(b.length).put(b);
        out.write(all);
        out.flush();
    }

    private byte[] read() throws IOException {
        int n = in.readInt();
        if (n < 0 || n > LARGEST) throw new IOException("Unexpected answer");
        byte[] b = new byte[n];
        in.readFully(b);
        return b;
    }

    private String[] ask(String text) throws IOException {
        write(Crypto.utf8(text));
        String[] r = new String(read(), StandardCharsets.UTF_8).split(" ", -1);
        if (r.length < 2 || !r[0].equals("SL1")) throw new IOException("Unexpected answer");
        return r;
    }

    /** What pairing gives: the PC, and the key to keep. */
    static final class Pairing {
        final Pc pc;
        final byte[] key;

        Pairing(Pc pc, byte[] key) {
            this.pc = pc;
            this.key = key;
        }
    }

    static Pairing pair(String host, int port, String phoneId, String code) throws IOException, GeneralSecurityException {
        try (Link l = new Link(host, port)) {
            Crypto.Pairing p = new Crypto.Pairing(phoneId, code);
            String[] r = l.ask("SL1 PAIR " + phoneId + " " + Crypto.hex(p.hello()));
            if (r[1].equals("NOCODE")) throw new Problem("There is no code to use yet. Press Pair a phone on the PC's Phone page, or on the box's setup page.", false);
            if (!r[1].equals("PAIR") || r.length < 3) throw new IOException("Unexpected answer");
            r = l.ask("SL1 PROOF " + Crypto.hex(p.prove(Crypto.unhex(r[2]))));
            if (r[1].equals("WRONG")) throw new Problem("That code isn't right. Check it and try again.", false);
            if (!r[1].equals("OK") || r.length < 5) throw new IOException("Unexpected answer");
            String name = new String(Crypto.unhex(r[4]), StandardCharsets.UTF_8);
            if (!p.pcIsRight(Crypto.unhex(r[2]), r[3], name)) throw new GeneralSecurityException("The PC could not prove itself");
            return new Pairing(new Pc(r[3], name, host, port), p.key());
        }
    }

    static Link open(String host, int port, String phoneId, byte[] key) throws IOException {
        Link l = new Link(host, port);
        try {
            byte[] mine = Crypto.random(32);
            String[] r = l.ask("SL1 HELLO " + phoneId + " " + Crypto.hex(mine));
            if (r[1].equals("UNKNOWN")) throw new Problem("This phone isn't paired any more. Pair it again with a new code.", true);
            if (!r[1].equals("HELLO") || r.length < 3) throw new IOException("Unexpected answer");
            byte[] theirs = Crypto.unhex(r[2]);
            l.toPc = Crypto.Channel.toPc(key, mine, theirs);
            l.fromPc = Crypto.Channel.fromPc(key, mine, theirs);
            return l;
        } catch (IOException | RuntimeException e) {
            l.close();
            throw e;
        }
    }

    synchronized void send(String json) throws IOException {
        try {
            write(toPc.seal(Crypto.utf8(json)));
        } catch (GeneralSecurityException e) {
            throw new IOException(e);
        }
    }

    String receive() throws IOException {
        try {
            return new String(fromPc.open(read()), StandardCharsets.UTF_8);
        } catch (GeneralSecurityException e) {
            throw new IOException("The connection was tampered with", e);
        }
    }

    @Override
    public void close() {
        try {
            socket.close();
        } catch (IOException ignored) {
            // Already closed.
        }
    }

    /** Asks the whole network who is there, and the last known address too, then waits for answers. */
    static Collection<Pc> find(int millis, String last) {
        Map<String, Pc> found = new LinkedHashMap<>();
        Map<String, String> pages = new java.util.HashMap<>();
        try (DatagramSocket s = new DatagramSocket()) {
            s.setBroadcast(true);
            byte[] q = Crypto.utf8("SongLight?");
            long end = System.currentTimeMillis() + millis;
            long again = 0;
            while (System.currentTimeMillis() < end) {
                if (System.currentTimeMillis() >= again) {
                    for (InetAddress a : everyone(last)) {
                        try {
                            s.send(new DatagramPacket(q, q.length, a, PORT));
                        } catch (IOException ignored) {
                            // Some networks don't carry it; others will.
                        }
                    }
                    again = System.currentTimeMillis() + 500;
                }
                s.setSoTimeout(200);
                DatagramPacket p = new DatagramPacket(new byte[512], 512);
                try {
                    s.receive(p);
                } catch (SocketTimeoutException e) {
                    continue;
                }
                String[] r = new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8).split(" ");
                if (r.length == 4 && r[0].equals("SongLight!")) {
                    try {
                        String name = new String(Crypto.unhex(r[3]), StandardCharsets.UTF_8);
                        found.put(r[2], new Pc(r[2], name, p.getAddress().getHostAddress(), Integer.parseInt(r[1])));
                    } catch (RuntimeException ignored) {
                        // Not an answer we understand.
                    }
                } else if (r.length == 3 && r[0].equals("SongLight+") && r[1].matches("\\d{1,5}")) {
                    pages.put(r[2], "http://" + p.getAddress().getHostAddress() + (r[1].equals("80") ? "/" : ":" + r[1] + "/"));
                }
            }
        } catch (IOException ignored) {
            // No network. The list stays empty.
        }
        for (Pc pc : found.values()) pc.page = pages.getOrDefault(pc.id, "");
        return found.values();
    }

    private static List<InetAddress> everyone(String last) throws IOException {
        List<InetAddress> all = new ArrayList<>();
        if (!last.isEmpty()) all.add(InetAddress.getByName(last));
        all.add(InetAddress.getByName("255.255.255.255"));
        for (NetworkInterface n : Collections.list(NetworkInterface.getNetworkInterfaces())) {
            if (!n.isUp()) continue;
            for (InterfaceAddress a : n.getInterfaceAddresses()) {
                if (a.getBroadcast() != null) all.add(a.getBroadcast());
            }
        }
        return all;
    }
}
