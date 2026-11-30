package com.budscontrol.app

import com.budscontrol.app.Protocol.Battery
import com.budscontrol.app.Protocol.DynSlider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Built from frames recorded from a realme Buds T310 (firmware 1.1.0.45). */
class ProtocolTest {
    private fun hex(s: String) = s.split(" ").filter { it.isNotEmpty() }.map { it.toInt(16).toByte() }.toByteArray()
    private fun ByteArray.hex() = joinToString(" ") { "%02x".format(it) }
    private fun one(s: String) = Protocol.FrameDecoder().feed(hex(s)).single()

    @Test fun encodesLikeTheBudsExpect() {
        assertEquals("aa 07 00 00 06 01 00 00 00", Protocol.encode(Protocol.Cmd.BATTERY_REQ, ByteArray(0), 0).hex())
        val r = Protocol.ancSet(Protocol.Anc.TRANSPARENCY)
        assertEquals("aa 0a 00 00 04 04 03 03 00 01 01 02", Protocol.encode(r.code, r.payload, 3).hex())
        val long = Protocol.encode(0x0129, ByteArray(200), 1)
        assertEquals((207 and 0x7F) or 0x80, long[1].toInt() and 0xFF)
        assertEquals(207 ushr 7, long[2].toInt())
        assertEquals(200, Protocol.FrameDecoder().feed(long).single().payload.size)
    }

    @Test fun decoderHandlesSplitJoinedAndGarbage() {
        val a = hex("aa 0f 00 00 06 81 00 08 00 00 03 01 5a 02 50 03 00")
        val b = hex("00 13 aa 07 08 00 01 05 19 00 00")
        val d = Protocol.FrameDecoder()
        assertTrue(d.feed(a.copyOf(5)).isEmpty())
        val out = d.feed(a.copyOfRange(5, a.size) + b)
        assertEquals(listOf(0x8106, 0x0501), out.map { it.code })
        assertEquals(8, out[1].header)
    }

    @Test fun parsesCapturedResponses() {
        val bat = Protocol.parseBattery(one("aa 0f 00 00 06 81 00 08 00 00 03 01 5a 02 50 03 00").payload)
        assertEquals(listOf(Battery(90, false), Battery(80, false), null), bat)
        assertEquals(Battery(55, true), Protocol.parseBattery(hex("00 01 01 b7"))[0])
        // a bud briefly reporting 0 % while going into the case
        assertNull(Protocol.parseBattery(hex("01 03 01 00 02 64 03 50"))[0])

        val fw = one("aa 22 00 00 05 81 01 1b 00 00 02 31 2c 32 2c 31 2e 31 2e 30 2e 34 35 2c 32 2c 32 2c 31 2e 31 2e 30 2e 34 35")
        assertEquals("1.1.0.45", Protocol.parseFirmware(fw.payload))
        assertEquals(listOf(1, 3), Protocol.parseStatus(hex("00 02 01 01 02 03")))

        val t = Protocol.parseTouch(hex("00 06 01 01 02 01 01 01 03 06 01 01 04 08 02 01 02 01 02 01 03 06 02 01 04 08"))
        assertEquals(6, t.size)
        assertEquals(0x01, t[Protocol.SIDE_LEFT to 0x0201])
        assertEquals(0x08, t[Protocol.SIDE_RIGHT to 0x0401])
        assertEquals("01 02 01 04 0b", Protocol.touchSet(Protocol.SIDE_RIGHT, 0x0401, 0x0B).payload.hex())

        assertEquals(Protocol.Anc.PARAM_MODE to Protocol.Anc.TRANSPARENCY, Protocol.parseAnc(hex("00 01 01 02")))
        assertEquals(Protocol.Anc.PARAM_CYCLE to 0x0B, Protocol.parseAnc(hex("03 02 01 0b")))
        assertNull(Protocol.parseAnc(hex("01")))
        assertEquals(mapOf(Protocol.Misc.DYNAMIC_AUDIO to true, Protocol.Misc.MULTIPOINT to false),
            Protocol.parseMisc(hex("00 02 1d 01 11 00")))
    }

    @Test fun soundSettingsRoundTrip() {
        val d = Protocol.parseDynamicEq(hex("00 03 fb 05 04 01 fb 05 00 02 fb 05 fe 03"))
        assertEquals(DynSlider(4, -5, 5), d[0])
        assertEquals(-2, d[2]!!.value)
        assertEquals("fb 05 03 02", Protocol.dynamicEqSet(2, 3).payload.hex())
        assertEquals("fb 05 fb 03", Protocol.dynamicEqSet(3, -9).payload.hex())

        val raw = hex("00 01 01 fa 06 04 07 43 75 73 74 6f 6d 31 06 32 00 00 fa 00 00 e8 03 06 a0 0f 00 40 1f 00 80 3e fb")
        val eq = Protocol.parseCustomEqs(raw).single()
        assertEquals(listOf("Custom1", 4, true, -6, 6), listOf(eq.name, eq.slot, eq.active, eq.lo, eq.hi))
        assertEquals(listOf(0, 0, 6, 0, 0, -5), eq.gains)
        // byte-identical to what realme Link sent for the same edit
        val set = Protocol.customEqSet(eq, listOf(0, 0, 6, 0, 0, 0))
        assertEquals(0x0418, set.code)
        assertEquals("02 fa 06 04 07 43 75 73 74 6f 6d 31 06 3e 00 00 fa 00 00 e8 03 06 a0 0f 00 40 1f 00 80 3e 00", set.payload.hex())
    }

    @Test fun updateVersions() {
        assertTrue(Updater.isNewer("1.3.1", "1.3.0"))
        assertTrue(Updater.isNewer("v2.0", "1.9.9"))
        assertTrue(!Updater.isNewer("1.3.0", "1.3.0"))
        assertTrue(!Updater.isNewer("1.2.9", "1.3.0"))
    }

    @Test fun devicesAndEvents() {
        val devs = Protocol.parseMultipoint(hex("00 02 02 00 00 00 00 01 06 02 01 03 50 43 31 02 00 00 00 00 02 0e 00 00 0b 54 65 73 74 20 50 68 6f 6e 65 31"))
        assertEquals(Protocol.PairedDevice("02:00:00:00:00:01", "PC1", true, true), devs[0])
        assertEquals(Protocol.PairedDevice("02:00:00:00:00:02", "Test Phone1", false, false), devs[1])
        assertEquals("01 02 00 00 00 00 02 01", Protocol.multipointOp("02:00:00:00:00:02", Protocol.DeviceOp.CONNECT).payload.hex())
        assertEquals(Protocol.GestureEvent(1, 0x0201, 1), Protocol.parseGestureEvent(hex("f1 01 01 02 01 00"), 1))
        val eq = Protocol.CustomEq(4, "Custom1", false, -6, 6, List(6) { 0 })
        assertEquals("03 fa 06 04 00", Protocol.customEqDelete(eq).payload.hex())
        assertTrue(Protocol.customEqAdd("Mine", List(6) { 0 }).payload.hex().startsWith("01 fa 06 00 04 4d 69 6e 65 06"))
    }

    @Test fun models() {
        assertEquals(0x063C12, Protocol.parseProductId(hex("00 12 3c 06")))
        assertNull(Protocol.parseProductId(hex("00 12")))
        assertEquals("realme Buds T310", Protocol.testedModel(0x063C12))
        assertTrue(Protocol.testedName("realme Buds T310") && !Protocol.testedName("realme Buds Air 6"))
        assertTrue(Protocol.looksLikeBuds("OPPO Enco Air3") && !Protocol.looksLikeBuds("Keyboard"))
    }

    @Test fun reportHidesAddressesAndNames() {
        val r = Report.requests()
        assertTrue(r.all { it.code shr 8 == 0x01 || it.code == 0x0200 })
        assertTrue(r.none { it.code == 0x0129 })
        val results = listOf(
            Protocol.req(0x0103) to hex("00 12 3c 06"),
            Protocol.req(0x0112) to hex("00 01 02 00 00 00 00 01 06 02 01 03 50 43 31"),
            Protocol.req(0x0107) to hex("00 09 00 00 00 00 02 aa 02 00 00 00 00 01"),
            Protocol.req(0x0113) to null,
        )
        val text = Report.format(Report.Info("1.5.0", "Android", "My buds", "1.0", 0x063C12), results, "02:00:00:00:00:09")
        assertTrue(text, text.contains("Product ID: 063C12 (tested)"))
        assertTrue(text.contains("Bluetooth name: (renamed)"))
        assertTrue(text.contains("0112 -> (list of 1 remembered devices, left out)"))
        assertTrue(text, text.contains("0107 -> 00 <address> aa <address>"))
        assertTrue(text.contains("No reply: 0113"))
        assertTrue(!text.contains("PC1"))
    }
}
