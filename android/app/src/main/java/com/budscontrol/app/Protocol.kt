package com.budscontrol.app

import java.util.UUID

/**
 * realme / OPPO earbuds control protocol (HeyMelody family). No Android code here.
 *
 * Frame: `AA <len: LEB128> <hdr: u16 LE> <cmd: u16 LE> <seq: u8> <plen: u16 LE> <payload>`.
 * `len` counts everything after itself. A response code is the request code | 0x8000,
 * and its payload usually starts with a status byte (0 = ok).
 */
object Protocol {
    const val PREAMBLE = 0xAA
    const val RESPONSE_BIT = 0x8000
    val VENDOR_UUID: UUID = UUID.fromString("0000079a-d102-11e1-9b23-00025b00a5a5")
    val SPP_UUID: UUID = UUID.fromString("00001101-0000-1000-8000-00805f9b34fb")

    object Cmd {
        const val PRODUCT_ID_REQ = 0x0103
        const val FIRMWARE_REQ = 0x0105
        const val BATTERY_REQ = 0x0106
        const val TOUCH_REQ = 0x0108
        const val STATUS_REQ = 0x0109
        const val ANC_REQ = 0x010C
        const val MISC_REQ = 0x010D
        const val EQ_REQ = 0x010F
        const val VOLUME_BOOST_REQ = 0x0110
        const val MULTIPOINT_REQ = 0x0112
        const val CUSTOM_EQ_REQ = 0x0122
        const val DYNAMIC_EQ_REQ = 0x012C
        const val NOTIFY = 0x0204
        const val SUBSCRIBE = 0x0205
        const val FIND_BUDS = 0x0400
        const val TOUCH_SET = 0x0401
        const val MISC_SET = 0x0403
        const val ANC_SET = 0x0404
        const val EQ_SET = 0x0406
        const val VOLUME_BOOST_SET = 0x0407
        const val MULTIPOINT_OP = 0x040B
        const val CUSTOM_EQ_SET = 0x0418
        const val DYNAMIC_EQ_SET = 0x041B
    }

    object Anc {
        const val OFF = 0x01
        const val TRANSPARENCY = 0x02
        const val ON = 0x08
        const val PARAM_MODE = 0x01
        const val PARAM_CYCLE = 0x02
    }

    object Misc {
        const val GAME_MODE = 0x06
        const val MULTIPOINT = 0x11
        const val WIND_NOISE = 0x1A
        const val DYNAMIC_AUDIO = 0x1D
    }

    object Notify {
        const val BATTERY = 0x01
        const val STATUS = 0x02
        const val ANC = 0x03
        const val SOUND = 0x04
        const val GAME_MODE = 0x05
        const val MULTIPOINT = 0x06
        const val DUAL_STATE = 0x0D
        /** Live gesture events: <side> <button> <gesture type> <action> [scene] */
        const val GESTURE = 0xF1
    }

    object DeviceOp {
        const val DISCONNECT = 0x00
        const val CONNECT = 0x01
        const val FORGET = 0x02
    }

    object EqOp {
        const val ADD = 0x01
        const val MODIFY = 0x02
        const val DELETE = 0x03
    }

    const val SIDE_LEFT = 0x01
    const val SIDE_RIGHT = 0x02
    const val EQ_CUSTOM = 0x04

    val EQ_PRESETS = listOf(0x00 to "Original", 0x01 to "Deep Bass", 0x02 to "Serenade", 0x03 to "Clear Bass", 0x04 to "Custom")
    val GESTURES = listOf(0x0201 to "Double tap", 0x0301 to "Triple tap", 0x0401 to "Press and hold")
    val ACTIONS = listOf(
        0x00 to "None",
        0x01 to "Play / pause",
        0x05 to "Previous track",
        0x06 to "Next track",
        0x0B to "Volume up",
        0x0C to "Volume down",
        0x08 to "Switch noise control",
        0x04 to "Voice assistant",
        0x0A to "Switch device",
    )
    /** Band centre frequencies (Hz) the custom equalizer writes. */
    val CUSTOM_EQ_FREQS = intArrayOf(62, 250, 1000, 4000, 8000, 16000)

    class Frame(val header: Int, val code: Int, val seq: Int, val payload: ByteArray) {
        val isResponse get() = code and RESPONSE_BIT != 0
        val ok get() = payload.isNotEmpty() && payload[0].toInt() == 0
        fun u(i: Int): Int = payload[i].toInt() and 0xFF
        override fun toString() = "%04x seq=%d [%s]".format(code, seq, payload.joinToString(" ") { "%02x".format(it) })
    }

    fun encode(code: Int, payload: ByteArray, seq: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream(payload.size + 10)
        out.write(PREAMBLE)
        var n = 7 + payload.size
        do {
            val b = n and 0x7F
            n = n ushr 7
            out.write(if (n != 0) b or 0x80 else b)
        } while (n != 0)
        out.write(0); out.write(0)
        out.write(code and 0xFF); out.write(code ushr 8)
        out.write(seq and 0xFF)
        out.write(payload.size and 0xFF); out.write(payload.size ushr 8)
        out.write(payload)
        return out.toByteArray()
    }

    /** Turns a byte stream into frames; tolerates split and joined reads and skips garbage. */
    class FrameDecoder {
        private var buf = ByteArray(0)

        fun feed(data: ByteArray, len: Int = data.size): List<Frame> {
            buf += data.copyOf(len)
            val frames = mutableListOf<Frame>()
            while (true) {
                val start = buf.indexOfFirst { (it.toInt() and 0xFF) == PREAMBLE }
                if (start < 0) { buf = ByteArray(0); return frames }
                if (start > 0) buf = buf.copyOfRange(start, buf.size)
                var length = 0; var shift = 0; var i = 1
                while (true) {
                    if (i >= buf.size) return frames
                    val b = buf[i].toInt() and 0xFF
                    length = length or ((b and 0x7F) shl shift)
                    shift += 7; i++
                    if (b and 0x80 == 0) break
                }
                if (buf.size < i + length) return frames
                val body = buf.copyOfRange(i, i + length)
                buf = buf.copyOfRange(i + length, buf.size)
                if (body.size < 7) continue
                fun u16(o: Int) = (body[o].toInt() and 0xFF) or ((body[o + 1].toInt() and 0xFF) shl 8)
                val plen = minOf(u16(5), body.size - 7)
                frames += Frame(u16(0), u16(2), body[4].toInt() and 0xFF, body.copyOfRange(7, 7 + plen))
            }
        }
    }

    // ------------------------------------------------------------------ requests

    class Req(val code: Int, val payload: ByteArray)

    private fun bytes(vararg v: Int) = ByteArray(v.size) { v[it].toByte() }

    fun req(code: Int) = Req(code, ByteArray(0))
    fun subscribe(vararg types: Int) = Req(Cmd.SUBSCRIBE, bytes(0x09, *types))
    fun touchReq() = Req(Cmd.TOUCH_REQ, bytes(0x02, 0x03, 0x01))
    fun touchSet(side: Int, gesture: Int, action: Int) =
        Req(Cmd.TOUCH_SET, bytes(0x01, side, gesture and 0xFF, gesture ushr 8, action))
    fun ancReq(param: Int) = Req(Cmd.ANC_REQ, bytes(param, 0x01))
    fun ancSet(mode: Int) = Req(Cmd.ANC_SET, bytes(Anc.PARAM_MODE, 0x01, mode))
    fun ancCycleSet(mask: Int) = Req(Cmd.ANC_SET, bytes(Anc.PARAM_CYCLE, 0x01, mask))
    fun miscReq(vararg types: Int) = Req(Cmd.MISC_REQ, bytes(types.size, *types))
    fun miscSet(kind: Int, on: Boolean) = Req(Cmd.MISC_SET, bytes(kind, if (on) 1 else 0))
    fun eqSet(preset: Int) = Req(Cmd.EQ_SET, bytes(preset))
    fun volumeBoostSet(on: Boolean) = Req(Cmd.VOLUME_BOOST_SET, bytes(if (on) 1 else 0))
    fun dynamicEqSet(band: Int, value: Int, lo: Int = -5, hi: Int = 5) =
        Req(Cmd.DYNAMIC_EQ_SET, bytes(lo, hi, value.coerceIn(lo, hi), band))

    /** Save gains into a custom EQ slot; the buds also make it the active preset. */
    fun customEqSet(eq: CustomEq, gains: List<Int>) = customEqWrite(EqOp.MODIFY, eq.slot, eq.name, eq.lo, eq.hi, gains)

    /** Create a custom EQ; the buds pick the slot. */
    fun customEqAdd(name: String, gains: List<Int>) = customEqWrite(EqOp.ADD, 0, name, -6, 6, gains)

    fun customEqDelete(eq: CustomEq) = Req(Cmd.CUSTOM_EQ_SET, bytes(EqOp.DELETE, eq.lo, eq.hi, eq.slot, 0))

    fun customEqWrite(op: Int, slot: Int, name: String, lo: Int, hi: Int, gains: List<Int>): Req {
        val n = name.toByteArray(Charsets.UTF_8).let { it.copyOf(minOf(it.size, 32)) }
        val out = java.io.ByteArrayOutputStream()
        out.write(bytes(op, lo, hi, slot, n.size))
        out.write(n)
        out.write(gains.size)
        CUSTOM_EQ_FREQS.zip(gains).forEach { (f, g) -> out.write(bytes(f and 0xFF, f ushr 8, g.coerceIn(lo, hi))) }
        return Req(Cmd.CUSTOM_EQ_SET, out.toByteArray())
    }

    /** Make the buds play a loud tone (true) or stop it. */
    fun findBuds(on: Boolean) = Req(Cmd.FIND_BUDS, bytes(if (on) 1 else 0))

    /** Connect, disconnect or forget one of the devices the buds remember. MAC as "AA:BB:...". */
    fun multipointOp(mac: String, op: Int): Req {
        val m = mac.split(":").map { it.toInt(16) }.toIntArray()
        return Req(Cmd.MULTIPOINT_OP, bytes(0x01, *m, op))
    }

    // ------------------------------------------------------------------ parsers

    data class Battery(val level: Int, val charging: Boolean)
    data class DynSlider(val value: Int, val lo: Int, val hi: Int)
    data class CustomEq(val slot: Int, val name: String, val active: Boolean, val lo: Int, val hi: Int, val gains: List<Int>)

    private fun ByteArray.u(i: Int) = this[i].toInt() and 0xFF
    private fun ByteArray.s(i: Int) = this[i].toInt()

    /** `<status|topic> <count> (<idx> <level|0x80 charging>)*`; index 1=L 2=R 3=case. */
    fun parseBattery(p: ByteArray): List<Battery?> {
        val out = MutableList<Battery?>(3) { null }
        var i = 2
        while (i + 1 < p.size) {
            val idx = p.u(i); val raw = p.u(i + 1); i += 2
            if (idx !in 1..3 || raw == 0xFF) continue
            val level = raw and 0x7F
            // 0 means "not reporting" (case closed, or a bud mid-way into the case); a connected bud
            // is never really at 0%.
            if (level == 0) continue
            out[idx - 1] = Battery(level, raw and 0x80 != 0)
        }
        return out
    }

    /** Case state per bud: 0 in the case, 1 out of the case (the T310 has no in-ear sensor), 3 seen rarely. */
    fun parseStatus(p: ByteArray): List<Int?> {
        val out = MutableList<Int?>(2) { null }
        var i = 2
        while (i + 1 < p.size) {
            if (p.u(i) in 1..2) out[p.u(i) - 1] = p.u(i + 1)
            i += 2
        }
        return out
    }

    /** Map of (side, gesture) -> action. */
    fun parseTouch(p: ByteArray): Map<Pair<Int, Int>, Int> {
        val out = mutableMapOf<Pair<Int, Int>, Int>()
        var i = 2
        while (i + 3 < p.size) {
            out[p.u(i) to (p.u(i + 1) or (p.u(i + 2) shl 8))] = p.u(i + 3)
            i += 4
        }
        return out
    }

    /** `<status|topic> <param> [0x01] <value>` -> (param, value) */
    fun parseAnc(p: ByteArray): Pair<Int, Int>? {
        val rest = p.size - 1
        if (rest != 2 && rest != 3) return null
        return p.u(1) to p.u(p.size - 1)
    }

    fun parseMisc(p: ByteArray): Map<Int, Boolean> {
        if (p.size < 2) return emptyMap()
        val out = mutableMapOf<Int, Boolean>()
        var i = 2
        repeat(p.u(1)) {
            if (i + 1 >= p.size) return out
            out[p.u(i)] = p.u(i + 1) == 1
            i += 2
        }
        return out
    }

    /** `<status> <count> (<min> <max> <value> <band>)*`; bands 1..3 (low, mid, high). */
    fun parseDynamicEq(p: ByteArray): List<DynSlider?> {
        val out = MutableList<DynSlider?>(3) { null }
        var i = 2
        while (i + 3 < p.size) {
            val band = p.u(i + 3)
            if (band in 1..3) out[band - 1] = DynSlider(p.s(i + 2), p.s(i), p.s(i + 1))
            i += 4
        }
        return out
    }

    /** `<status> <count> (<active> <min> <max> <slot> <nlen> <name> <nbands> (<freq:u16> <gain:i8>)*)*` */
    fun parseCustomEqs(p: ByteArray): List<CustomEq> {
        if (p.size < 2) return emptyList()
        val out = mutableListOf<CustomEq>()
        var i = 2
        repeat(p.u(1)) {
            if (i + 5 > p.size) return out
            val active = p.u(i) == 1; val lo = p.s(i + 1); val hi = p.s(i + 2); val slot = p.u(i + 3); val nlen = p.u(i + 4)
            i += 5
            if (i + nlen >= p.size) return out
            val name = String(p, i, nlen, Charsets.UTF_8)
            i += nlen
            val nb = p.u(i); i++
            if (i + 3 * nb > p.size) return out
            val gains = (0 until nb).map { p.s(i + 3 * it + 2) }
            i += 3 * nb
            out += CustomEq(slot, name, active, lo, hi, gains)
        }
        return out
    }

    /** Buds this app has been tested with, by the product ID they report (`0103`). */
    val TESTED_MODELS = mapOf(0x063C12 to "realme Buds T310")

    fun testedModel(productId: Int): String? = TESTED_MODELS[productId]

    /** True when a tested model has this Bluetooth name (before connecting we only know the name). */
    fun testedName(name: String) = TESTED_MODELS.values.any { it.equals(name.trim(), ignoreCase = true) }

    /** Bluetooth names of the buds that speak this protocol (realme, OPPO and OnePlus share it). */
    fun looksLikeBuds(name: String): Boolean {
        val n = name.trim().lowercase()
        return listOf("realme buds", "realme air", "oppo enco", "oneplus buds", "oneplus nord buds").any { n.startsWith(it) }
    }

    /** `<status> <id: 3 bytes LE>`, e.g. `00 12 3c 06` = `063C12`. */
    fun parseProductId(p: ByteArray): Int? =
        if (p.size < 4) null else p.u(1) or (p.u(2) shl 8) or (p.u(3) shl 16)

    data class PairedDevice(val mac: String, val name: String, val connected: Boolean, val thisDevice: Boolean)

    /** `<status> <count> (<mac:6> <reserved> <state: 2=connected> <self> <nlen> <name>)*` */
    fun parseMultipoint(p: ByteArray): List<PairedDevice> {
        if (p.size < 2) return emptyList()
        val out = mutableListOf<PairedDevice>()
        var i = 2
        repeat(p.u(1)) {
            if (i + 10 > p.size) return out
            val nlen = p.u(i + 9)
            if (i + 10 + nlen > p.size) return out
            val mac = (0 until 6).joinToString(":") { "%02X".format(p.u(i + it)) }
            out += PairedDevice(mac, String(p, i + 10, nlen, Charsets.UTF_8), p.u(i + 7) == 2, p.u(i + 8) == 1)
            i += 10 + nlen
        }
        return out
    }

    data class GestureEvent(val side: Int, val gesture: Int, val action: Int)

    /** Topic payload after the topic byte: `<side> <button> <gesture type> <action> [scene]`. */
    fun parseGestureEvent(p: ByteArray, offset: Int = 0): GestureEvent? {
        if (p.size < offset + 4) return null
        return GestureEvent(p.u(offset), p.u(offset + 1) or (p.u(offset + 2) shl 8), p.u(offset + 3))
    }

    /** Text like `1,2,1.1.0.45,2,2,1.1.0.45`: (part, kind, version) triples, kind 2 = firmware. */
    fun parseFirmware(p: ByteArray): String {
        if (p.size < 2) return ""
        val text = String(p, 2, p.size - 2, Charsets.US_ASCII).trimEnd('\u0000').trim()
        val parts = text.split(",")
        if (parts.size % 3 != 0) return text
        val versions = parts.chunked(3).filter { it[1] == "2" }.map { it[2] }.distinct()
        return if (versions.isEmpty()) text else versions.joinToString(" / ")
    }
}
