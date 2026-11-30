package com.budscontrol.app

import com.budscontrol.app.Protocol.Cmd
import com.budscontrol.app.Protocol.Req

/**
 * A device report for adding support for new buds: the buds' answers to read-only queries, as
 * hex. Making it changes nothing on the buds. Bluetooth addresses and the names of other devices
 * are left out, so the report can be posted in a public GitHub issue.
 */
object Report {
    const val ISSUE_URL = "https://github.com/aadhi220/buds-control/issues/new?template=new-buds.yml"
    const val GUIDE_URL = "https://github.com/aadhi220/buds-control#request-support-for-other-buds"

    data class Info(val app: String, val platform: String, val name: String, val firmware: String, val productId: Int?)

    /** The read-only queries the report sends, in order. */
    fun requests(): List<Req> {
        val out = mutableListOf<Req>()
        for (code in 0x0100..0x0130) when (code) {
            Cmd.TOUCH_REQ -> out += Protocol.touchReq()
            Cmd.ANC_REQ -> out += listOf(Protocol.ancReq(Protocol.Anc.PARAM_MODE), Protocol.ancReq(Protocol.Anc.PARAM_CYCLE))
            Cmd.MISC_REQ -> (0x01..0x30).chunked(16).forEach { out += Protocol.miscReq(*it.toIntArray()) }
            0x0129 -> Unit // live diagnostics: different on every read
            0x012A -> out += Req(code, byteArrayOf(0x01))
            else -> out += Protocol.req(code)
        }
        out += Protocol.req(0x0200)
        return out
    }

    private fun hex(b: ByteArray) = b.joinToString(" ") { "%02x".format(it) }

    private fun macBytes(mac: String): ByteArray? =
        mac.split(":").takeIf { it.size == 6 }?.map { it.toInt(16).toByte() }?.toByteArray()

    /** Hex with every known Bluetooth address (either byte order) replaced by `<address>`. */
    private fun redactedHex(b: ByteArray, macs: List<ByteArray>): String {
        val parts = mutableListOf<String>()
        var i = 0
        while (i < b.size) {
            val hit = i + 6 <= b.size && macs.any { m ->
                val w = b.copyOfRange(i, i + 6)
                w.contentEquals(m) || w.contentEquals(m.reversedArray())
            }
            if (hit) { parts += "<address>"; i += 6 } else { parts += "%02x".format(b[i]); i++ }
        }
        return parts.joinToString(" ")
    }

    /** The Bluetooth name only if it is a model name; a renamed device may carry a person's name. */
    private fun modelName(name: String) = if (Protocol.looksLikeBuds(name)) name else "(renamed)"

    fun format(info: Info, results: List<Pair<Req, ByteArray?>>, budsMac: String): String {
        val macs = mutableListOf<ByteArray>()
        macBytes(budsMac)?.let { macs += it }
        results.filter { it.first.code == Cmd.MULTIPOINT_REQ }.forEach { (_, reply) ->
            reply?.let { r -> Protocol.parseMultipoint(r).forEach { d -> macBytes(d.mac)?.let { macs += it } } }
        }
        val product = info.productId?.let { id ->
            "%06X".format(id) + if (Protocol.testedModel(id) != null) " (tested)" else " (not tested yet)"
        } ?: "unknown"
        val silent = mutableListOf<String>()
        return buildString {
            append("### Buds Control device report\n\n")
            append("- App: Buds Control ${info.app} (${info.platform})\n")
            append("- Bluetooth name: ${modelName(info.name)}\n")
            append("- Product ID: $product\n")
            append("- Firmware: ${info.firmware.ifEmpty { "unknown" }}\n\n")
            append("Replies to read-only queries (hex; the first byte is the status, 00 = OK):\n\n```\n")
            for ((req, reply) in results) {
                val ask = "%04X".format(req.code) + if (req.payload.isEmpty()) "" else " " + hex(req.payload)
                when {
                    reply == null -> silent += ask
                    req.code == Cmd.MULTIPOINT_REQ ->
                        append("$ask -> (list of ${Protocol.parseMultipoint(reply).size} remembered devices, left out)\n")
                    else -> append("$ask -> ${redactedHex(reply, macs)}\n")
                }
            }
            append("```\n")
            if (silent.isNotEmpty()) append("\nNo reply: ${silent.joinToString(", ")}\n")
        }
    }
}
