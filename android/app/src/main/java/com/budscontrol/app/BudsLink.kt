package com.budscontrol.app

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.BluetoothSocket
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.util.Log
import com.budscontrol.app.Protocol.Cmd
import com.budscontrol.app.Protocol.Req
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** `Choose`: no buds picked yet. `NoDevice`: the picked buds are no longer paired. */
enum class Link { NoPermission, BluetoothOff, Choose, NoDevice, Waiting, Connecting, Connected }

/** A paired device as shown in the buds picker. */
data class BudsChoice(val address: String, val name: String, val connected: Boolean)

data class BudsState(
    val link: Link = Link.Waiting,
    val name: String = "",
    val address: String = "",
    /** The model ID the buds report (`0103`); tells tested models from new ones. */
    val productId: Int? = null,
    val firmware: String = "",
    val battery: List<Protocol.Battery?> = listOf(null, null, null), // left, right, case
    val wear: List<Int?> = listOf(null, null),
    val anc: Int? = null,
    val ancCycle: Int = 0,
    val gestures: Map<Pair<Int, Int>, Int> = emptyMap(),
    val gameMode: Boolean? = null,
    val multipoint: Boolean? = null,
    val dynamicAudio: Boolean? = null,
    val dynamic: List<Protocol.DynSlider?> = listOf(null, null, null),
    val eq: Int? = null,
    val customEqs: List<Protocol.CustomEq> = emptyList(),
    val volumeBoost: Boolean? = null,
    val windNoise: Boolean? = null,
    val devices: List<Protocol.PairedDevice> = emptyList(),
    /** Most recent live gesture plus a counter so repeats are still seen. */
    val lastGesture: Pair<Int, Protocol.GestureEvent>? = null,
)

/**
 * Keeps the control link to the earbuds. Event-driven: it sleeps until the buds connect
 * (ACL broadcast), a command is queued, or a keepalive is due after 30 s of silence.
 * A reader thread blocks on the socket and only wakes when the buds send something.
 */
@SuppressLint("MissingPermission") // every Bluetooth call is behind hasPermission()
class BudsLink(private val context: Context) {
    private val _state = MutableStateFlow(BudsState())
    val state: StateFlow<BudsState> = _state

    private val jobs = LinkedBlockingQueue<Req>()
    private val wake = LinkedBlockingQueue<Unit>()
    private val responses = LinkedBlockingQueue<Protocol.Frame>()
    private val connected = ConcurrentHashMap.newKeySet<String>()
    private val probes = LinkedBlockingQueue<Probe>()

    private class Probe(val reqs: List<Req>, val done: (List<Pair<Req, ByteArray?>>) -> Unit)

    @Volatile private var stopped = false
    @Volatile private var force = false
    @Volatile private var socket: BluetoothSocket? = null
    @Volatile private var waitingFor = -1
    @Volatile private var linkDead = false
    @Volatile private var lastRx = 0L

    private val adapter: BluetoothAdapter? get() = context.getSystemService(BluetoothManager::class.java)?.adapter

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(c: Context, intent: Intent) {
            val dev = intent.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice::class.java)
            when (intent.action) {
                BluetoothDevice.ACTION_ACL_CONNECTED -> dev?.let { connected += it.address }
                BluetoothDevice.ACTION_ACL_DISCONNECTED -> dev?.let { connected -= it.address }
            }
            wake.offer(Unit)
        }
    }

    @Volatile var running = false
        private set
    private var worker: Thread? = null

    /** Start (or restart after [stop]) the link. Safe to call repeatedly. */
    @Synchronized
    fun start() {
        if (running) return
        running = true
        jobs.clear() // anything queued after this call must survive the restart
        val previous = worker
        worker = thread(name = "buds-link", isDaemon = true) {
            previous?.join() // a stopped link must finish before a new one begins
            stopped = false
            jobs.removeIf { it === WAKE }
            wake.clear()
            val filter = IntentFilter().apply {
                addAction(BluetoothDevice.ACTION_ACL_CONNECTED)
                addAction(BluetoothDevice.ACTION_ACL_DISCONNECTED)
                addAction(BluetoothAdapter.ACTION_STATE_CHANGED)
            }
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
            loadConnectedDevices()
            try {
                run()
            } finally {
                runCatching { context.unregisterReceiver(receiver) }
                _state.update { BudsState(link = Link.Waiting, name = it.name) }
            }
        }
    }

    @Synchronized
    fun stop() {
        if (!running) return
        running = false
        stopped = true
        wake.offer(Unit)
        jobs.offer(WAKE)
        runCatching { socket?.close() }
    }

    /** Open the control link even if the buds are not connected for audio. */
    fun connectNow() {
        force = true
        wake.offer(Unit)
    }

    /** Switch to other buds: drops the current link and connects to the new ones. */
    fun select(address: String) {
        Prefs.setDevice(context, address)
        runCatching { socket?.close() }
        connectNow()
    }

    /**
     * Send read-only requests once each (for the device report). [done] runs on the link thread
     * with the raw replies, null where the buds didn't answer. Only runs while connected.
     */
    fun probe(reqs: List<Req>, done: (List<Pair<Req, ByteArray?>>) -> Unit) {
        probes.offer(Probe(reqs, done))
        jobs.offer(WAKE)
    }

    /** Paired devices for the picker: buds connected now first, then other buds, then (with [all]) the rest. */
    fun pairedDevices(all: Boolean): List<BudsChoice> {
        if (!hasPermission()) return emptyList()
        return (adapter?.bondedDevices ?: emptySet())
            .map { BudsChoice(it.address, it.name ?: it.address, it.address in connected) }
            .filter { all || Protocol.looksLikeBuds(it.name) }
            .sortedWith(compareBy({ !Protocol.looksLikeBuds(it.name) }, { !it.connected }, { it.name }))
    }

    fun onPermissionChanged() {
        loadConnectedDevices()
        wake.offer(Unit)
    }

    // ------------------------------------------------------------ commands

    private fun submit(vararg reqs: Req) = reqs.forEach { jobs.offer(it) }

    fun setAnc(mode: Int) = submit(Protocol.ancSet(mode), Protocol.ancReq(Protocol.Anc.PARAM_MODE))

    /** Step to the next noise mode, using the same set as the buds' press-and-hold cycle. */
    fun cycleAnc() {
        val s = _state.value
        val all = listOf(Protocol.Anc.OFF, Protocol.Anc.TRANSPARENCY, Protocol.Anc.ON)
        val modes = all.filter { s.ancCycle and it != 0 }.takeIf { it.size >= 2 } ?: all
        val next = modes[(modes.indexOf(s.anc) + 1) % modes.size]
        setAnc(next)
    }
    fun setAncCycle(mask: Int) = submit(Protocol.ancCycleSet(mask), Protocol.ancReq(Protocol.Anc.PARAM_CYCLE))
    fun setGesture(side: Int, gesture: Int, action: Int) = submit(Protocol.touchSet(side, gesture, action), Protocol.touchReq())
    fun setMisc(kind: Int, on: Boolean) = submit(Protocol.miscSet(kind, on), Protocol.miscReq(kind))
    fun setEq(preset: Int) = submit(Protocol.eqSet(preset), Protocol.req(Cmd.EQ_REQ))
    fun setVolumeBoost(on: Boolean) = submit(Protocol.volumeBoostSet(on), Protocol.req(Cmd.VOLUME_BOOST_REQ))
    fun setDynamicBand(band: Int, value: Int) {
        val s = _state.value.dynamic[band - 1]
        submit(Protocol.dynamicEqSet(band, value, s?.lo ?: -5, s?.hi ?: 5), Protocol.req(Cmd.DYNAMIC_EQ_REQ))
    }
    fun findBuds(on: Boolean) = submit(Protocol.findBuds(on))

    /** Re-read what the buds' own buttons can change; the T310 does not announce those changes. */
    fun refreshControls() = submit(
        Protocol.ancReq(Protocol.Anc.PARAM_MODE),
        Protocol.miscReq(Protocol.Misc.GAME_MODE, Protocol.Misc.DYNAMIC_AUDIO, Protocol.Misc.MULTIPOINT, Protocol.Misc.WIND_NOISE),
        Protocol.req(Cmd.EQ_REQ),
        Protocol.req(Cmd.STATUS_REQ),
    )
    fun deviceOp(mac: String, op: Int) = submit(Protocol.multipointOp(mac, op), Protocol.req(Cmd.MULTIPOINT_REQ))
    fun addCustomEq(name: String, gains: List<Int>) =
        submit(Protocol.customEqAdd(name, gains), Protocol.req(Cmd.CUSTOM_EQ_REQ), Protocol.req(Cmd.EQ_REQ))
    fun renameCustomEq(eq: Protocol.CustomEq, name: String) = submit(
        Protocol.customEqWrite(Protocol.EqOp.MODIFY, eq.slot, name, eq.lo, eq.hi, eq.gains),
        Protocol.req(Cmd.CUSTOM_EQ_REQ), Protocol.req(Cmd.EQ_REQ),
    )
    fun deleteCustomEq(eq: Protocol.CustomEq) =
        submit(Protocol.customEqDelete(eq), Protocol.req(Cmd.CUSTOM_EQ_REQ), Protocol.req(Cmd.EQ_REQ))

    fun setCustomEq(eq: Protocol.CustomEq, gains: List<Int>) =
        submit(Protocol.customEqSet(eq, gains), Protocol.req(Cmd.EQ_REQ), Protocol.req(Cmd.CUSTOM_EQ_REQ))

    // ------------------------------------------------------------ connection

    private fun hasPermission() =
        context.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED

    private fun waitWake(seconds: Long) {
        wake.poll(seconds, TimeUnit.SECONDS)
        wake.clear()
    }

    /** Seed the set of connected devices from the audio profiles; ACL broadcasts keep it current. */
    private fun loadConnectedDevices() {
        if (!hasPermission()) return
        val ad = adapter ?: return
        for (profile in listOf(BluetoothProfile.A2DP, BluetoothProfile.HEADSET)) {
            ad.getProfileProxy(context, object : BluetoothProfile.ServiceListener {
                override fun onServiceConnected(p: Int, proxy: BluetoothProfile) {
                    proxy.connectedDevices.forEach { connected += it.address }
                    ad.closeProfileProxy(p, proxy)
                    wake.offer(Unit)
                }
                override fun onServiceDisconnected(p: Int) {}
            }, profile)
        }
    }

    /**
     * The chosen buds' address. Earlier versions picked the buds by name without asking, so after
     * an update (there is battery history) keep using those and skip the picker.
     */
    private fun chosenAddress(): String? {
        Prefs.device(context)?.let { return it }
        if (!java.io.File(context.filesDir, "battery.csv").exists()) return null
        val dev = pairedDevices(all = false).firstOrNull() ?: return null
        Prefs.setDevice(context, dev.address)
        return dev.address
    }

    private fun update(f: (BudsState) -> BudsState) = _state.update(f)

    private fun run() {
        var backoff = 2L
        while (!stopped) {
            if (!hasPermission()) { update { it.copy(link = Link.NoPermission) }; waitWake(60); continue }
            val ad = adapter
            if (ad == null || !ad.isEnabled) { update { it.copy(link = Link.BluetoothOff) }; waitWake(60); continue }
            val address = chosenAddress()
            if (address == null) { update { it.copy(link = Link.Choose) }; waitWake(60); continue }
            if (_state.value.address != address) update { BudsState(link = it.link, address = address) }
            val dev = ad.bondedDevices?.firstOrNull { it.address == address }
            if (dev == null) { update { it.copy(link = Link.NoDevice) }; waitWake(60); continue }
            update { it.copy(name = dev.name ?: "realme Buds") }
            if (dev.address !in connected && !force) {
                update { it.copy(link = Link.Waiting) }
                waitWake(60)
                continue
            }
            force = false

            update { it.copy(link = Link.Connecting) }
            val sock = try {
                connect(dev, Protocol.VENDOR_UUID) ?: connect(dev, Protocol.SPP_UUID) ?: throw IOException("no service")
            } catch (e: IOException) {
                Log.i(TAG, "connect failed: $e")
                update { it.copy(link = Link.Waiting) }
                waitWake(backoff)
                backoff = (backoff * 2).coerceAtMost(30)
                continue
            }
            backoff = 2
            socket = sock
            try {
                session(sock)
            } catch (e: IOException) {
                Log.i(TAG, "link lost: $e")
            } finally {
                runCatching { sock.close() }
                socket = null
                update { it.copy(link = Link.Waiting, battery = listOf(null, null, null), wear = listOf(null, null)) }
            }
            if (!stopped) Thread.sleep(1000)
        }
    }

    private fun connect(dev: BluetoothDevice, uuid: java.util.UUID): BluetoothSocket? = try {
        dev.createRfcommSocketToServiceRecord(uuid).also { it.connect() }
    } catch (e: IOException) {
        null
    }

    private fun session(sock: BluetoothSocket) {
        linkDead = false
        lastRx = System.currentTimeMillis()
        jobs.removeIf { it === WAKE }
        thread(name = "buds-rx", isDaemon = true) { readLoop(sock) }
        update { it.copy(link = Link.Connected) }

        val out = sock.outputStream
        var seq = 0
        fun request(req: Req, tries: Int = RETRIES, timeoutMs: Long = REQUEST_TIMEOUT_MS): Protocol.Frame? {
            val want = req.code or Protocol.RESPONSE_BIT
            repeat(tries) {
                if (linkDead) throw IOException("socket closed")
                responses.clear()
                waitingFor = want
                out.write(Protocol.encode(req.code, req.payload, seq))
                out.flush()
                seq = (seq + 1) and 0xFF
                val frame = responses.poll(timeoutMs, TimeUnit.MILLISECONDS)
                if (frame === DEAD) throw IOException("socket closed")
                if (frame != null) { waitingFor = -1; return frame }
            }
            waitingFor = -1
            return null
        }

        initJobs().forEach { request(it) }
        while (!stopped) {
            val idle = KEEPALIVE_MS - (System.currentTimeMillis() - lastRx)
            val job = jobs.poll(idle.coerceAtLeast(0), TimeUnit.MILLISECONDS)
            if (linkDead) throw IOException("socket closed")
            when {
                job == null -> if (request(Protocol.req(Cmd.BATTERY_REQ)) == null) throw IOException("no reply to keepalive")
                job === WAKE -> Unit
                else -> request(job)
            }
            while (true) {
                val probe = probes.poll() ?: break
                probe.done(probe.reqs.map { it to request(it, tries = 1, timeoutMs = PROBE_TIMEOUT_MS)?.payload })
            }
        }
    }

    private fun readLoop(sock: BluetoothSocket) {
        val decoder = Protocol.FrameDecoder()
        val buf = ByteArray(4096)
        try {
            val input = sock.inputStream
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                lastRx = System.currentTimeMillis()
                for (frame in decoder.feed(buf, n)) {
                    runCatching { dispatch(frame) }.onFailure { Log.w(TAG, "bad frame $frame", it) }
                    if (frame.code == waitingFor) responses.offer(frame)
                }
            }
        } catch (_: IOException) {
        } finally {
            linkDead = true
            jobs.offer(WAKE)
            responses.offer(DEAD)
        }
    }

    private fun initJobs() = listOf(
        Protocol.req(Cmd.PRODUCT_ID_REQ),
        Protocol.req(Cmd.BATTERY_REQ),
        Protocol.req(Cmd.FIRMWARE_REQ),
        Protocol.req(Cmd.STATUS_REQ),
        Protocol.ancReq(Protocol.Anc.PARAM_MODE),
        Protocol.ancReq(Protocol.Anc.PARAM_CYCLE),
        Protocol.touchReq(),
        Protocol.miscReq(Protocol.Misc.GAME_MODE, Protocol.Misc.DYNAMIC_AUDIO, Protocol.Misc.MULTIPOINT, Protocol.Misc.WIND_NOISE),
        Protocol.req(Cmd.MULTIPOINT_REQ),
    ) + soundJobs() + Protocol.subscribe(
        Protocol.Notify.BATTERY, Protocol.Notify.STATUS, Protocol.Notify.ANC, Protocol.Notify.SOUND, Protocol.Notify.GAME_MODE,
        Protocol.Notify.MULTIPOINT, Protocol.Notify.DUAL_STATE, Protocol.Notify.GESTURE,
    )

    private fun soundJobs() = listOf(
        Protocol.req(Cmd.EQ_REQ),
        Protocol.req(Cmd.DYNAMIC_EQ_REQ),
        Protocol.req(Cmd.CUSTOM_EQ_REQ),
        Protocol.req(Cmd.VOLUME_BOOST_REQ),
    )

    // ------------------------------------------------------------ incoming frames

    private fun dispatch(f: Protocol.Frame) {
        val p = f.payload
        if (f.code == Cmd.NOTIFY) return dispatchNotify(p)
        if (!f.isResponse || !f.ok) return
        when (f.code and Protocol.RESPONSE_BIT.inv()) {
            Cmd.BATTERY_REQ -> update { it.copy(battery = Protocol.parseBattery(p)) }
            Cmd.PRODUCT_ID_REQ -> update { it.copy(productId = Protocol.parseProductId(p)) }
            Cmd.FIRMWARE_REQ -> update { it.copy(firmware = Protocol.parseFirmware(p)) }
            Cmd.STATUS_REQ -> update { it.copy(wear = Protocol.parseStatus(p)) }
            Cmd.TOUCH_REQ -> update { it.copy(gestures = it.gestures + Protocol.parseTouch(p)) }
            Cmd.ANC_REQ -> applyAnc(Protocol.parseAnc(p))
            Cmd.MISC_REQ -> update { s ->
                var n = s
                for ((kind, on) in Protocol.parseMisc(p)) n = when (kind) {
                    Protocol.Misc.GAME_MODE -> n.copy(gameMode = on)
                    Protocol.Misc.MULTIPOINT -> n.copy(multipoint = on)
                    Protocol.Misc.DYNAMIC_AUDIO -> n.copy(dynamicAudio = on)
                    Protocol.Misc.WIND_NOISE -> n.copy(windNoise = on)
                    else -> n
                }
                n
            }
            Cmd.EQ_REQ -> if (p.size >= 2) update { it.copy(eq = f.u(1)) }
            Cmd.DYNAMIC_EQ_REQ -> update { it.copy(dynamic = Protocol.parseDynamicEq(p)) }
            Cmd.CUSTOM_EQ_REQ -> update { it.copy(customEqs = Protocol.parseCustomEqs(p)) }
            Cmd.VOLUME_BOOST_REQ -> if (p.size >= 2) update { it.copy(volumeBoost = f.u(1) == 1) }
            Cmd.MULTIPOINT_REQ -> update { it.copy(devices = Protocol.parseMultipoint(p)) }
        }
    }

    private fun dispatchNotify(p: ByteArray) {
        if (p.isEmpty()) return
        when (p[0].toInt() and 0xFF) {
            Protocol.Notify.BATTERY -> update { s ->
                val new = Protocol.parseBattery(p)
                s.copy(battery = s.battery.zip(new) { old, n -> n ?: old })
            }
            Protocol.Notify.STATUS -> update { it.copy(wear = Protocol.parseStatus(p)) }
            Protocol.Notify.ANC -> applyAnc(Protocol.parseAnc(p))
            Protocol.Notify.GAME_MODE -> if (p.size >= 2) update { it.copy(gameMode = p.last().toInt() == 1) }
            Protocol.Notify.MULTIPOINT, Protocol.Notify.DUAL_STATE -> submit(Protocol.req(Cmd.MULTIPOINT_REQ))
            Protocol.Notify.GESTURE -> Protocol.parseGestureEvent(p, 1)?.let { ev ->
                update { s -> s.copy(lastGesture = ((s.lastGesture?.first ?: 0) + 1) to ev) }
            }
            Protocol.Notify.SOUND -> submit(*(soundJobs() + Protocol.miscReq(Protocol.Misc.DYNAMIC_AUDIO)).toTypedArray())
        }
    }

    private fun applyAnc(parsed: Pair<Int, Int>?) {
        val (param, value) = parsed ?: return
        when (param) {
            Protocol.Anc.PARAM_MODE -> update { it.copy(anc = value) }
            Protocol.Anc.PARAM_CYCLE -> update { it.copy(ancCycle = value) }
        }
    }

    companion object {
        private const val TAG = "BudsLink"
        private const val REQUEST_TIMEOUT_MS = 2000L
        private const val RETRIES = 3
        /** The device report asks many things the buds may not know; don't wait long for each. */
        private const val PROBE_TIMEOUT_MS = 1200L
        private const val KEEPALIVE_MS = 30_000L
        private val WAKE = Req(-1, ByteArray(0))
        private val DEAD = Protocol.Frame(0, -1, 0, ByteArray(0))
    }
}
