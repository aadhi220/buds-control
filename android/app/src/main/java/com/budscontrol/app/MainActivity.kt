@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)

package com.budscontrol.app

import android.Manifest
import android.app.Application
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.scale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Checkbox
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.text.font.FontFamily
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.budscontrol.app.Protocol.Anc
import com.budscontrol.app.Protocol.Misc
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

class BudsViewModel(app: Application) : AndroidViewModel(app) {
    val link = BudsApp.of(app).link
}

class MainActivity : ComponentActivity() {
    private fun notificationsAllowed() =
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val ctx = LocalContext.current
            val colors = if (isSystemInDarkTheme()) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
            MaterialTheme(colorScheme = colors) {
                val vm: BudsViewModel = viewModel()
                val app = BudsApp.of(ctx)
                val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
                    vm.link.onPermissionChanged()
                    app.startBackground()
                }
                val state by vm.link.state.collectAsStateWithLifecycle()
                LaunchedEffect(Unit) {
                    vm.link.start() // works in the foreground even if the service can't start
                    if (!app.startBackground() || !notificationsAllowed()) {
                        permission.launch(arrayOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.POST_NOTIFICATIONS))
                    }
                }
                Surface(color = MaterialTheme.colorScheme.surface) {
                    BudsScreen(state, vm.link) {
                        permission.launch(arrayOf(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.POST_NOTIFICATIONS))
                    }
                }
            }
        }
    }
}

private val Ok = Color(0xFF2FBF6A)

@Composable
private fun Muted(text: String, modifier: Modifier = Modifier, size: Int = 13) =
    Text(text, modifier, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = size.sp)

@Composable
private fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Card(
        Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(24.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
    ) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Medium)
            content()
        }
    }
}

@Composable
private fun SwitchRow(label: String, checked: Boolean, enabled: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp)
        .toggleable(checked, enabled = enabled, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f).padding(end = 12.dp),
            color = MaterialTheme.colorScheme.onSurface.copy(alpha = if (enabled) 1f else 0.48f))
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}

@Composable
private fun DeviceHeader(state: BudsState, onConnect: () -> Unit, onAllow: () -> Unit) {
    val status = when (state.link) {
        Link.NoPermission -> "Bluetooth permission needed"
        Link.BluetoothOff -> "Bluetooth is off"
        Link.Choose -> "Choose your buds"
        Link.NoDevice -> "Your buds aren't paired anymore"
        Link.Waiting -> "Waiting for buds to connect…"
        Link.Connecting -> "Connecting…"
        Link.Connected -> "Connected"
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(state.name.ifEmpty { "realme Buds" }, Modifier.semantics { heading() },
                style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val color = when (state.link) {
                    Link.Connected -> Ok
                    Link.Connecting -> MaterialTheme.colorScheme.tertiary
                    else -> MaterialTheme.colorScheme.outline
                }
                Box(Modifier.size(8.dp).background(color, CircleShape))
                Muted(status)
            }
        }
        when (state.link) {
            Link.Waiting -> FilledTonalButton(onClick = onConnect) { Text("Connect") }
            Link.NoPermission -> FilledTonalButton(onClick = onAllow) { Text("Allow") }
            else -> Unit
        }
    }
}

@Composable
private fun BatterySummary(state: BudsState) {
    val colors = MaterialTheme.colorScheme
    Surface(shape = RoundedCornerShape(28.dp), color = colors.primaryContainer) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Battery", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Medium)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                listOf("Left bud", "Right bud", "Case").forEachIndexed { i, label ->
                    val battery = state.battery[i]
                    val wear = if (i < 2) when (state.wear[i]) {
                        0 -> "In case"
                        1, 3 -> "Out of case" // no in-ear sensor on these buds
                        else -> null
                    } else null
                    val detail = listOfNotNull("Charging".takeIf { battery?.charging == true }, wear).joinToString(" · ")
                    Column(Modifier.weight(1f).semantics(mergeDescendants = true) {},
                        verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Icon(painterResource(if (i == 2) R.drawable.ic_buds_case else R.drawable.ic_bud_left),
                            contentDescription = null, modifier = Modifier.size(40.dp).scale(if (i == 1) -1f else 1f, 1f))
                        Text(label, style = MaterialTheme.typography.labelLarge)
                        Text(battery?.let { "${it.level}%" } ?: "—",
                            style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
                        if (battery != null) {
                            LinearProgressIndicator(
                                progress = { battery.level / 100f }, modifier = Modifier.fillMaxWidth().height(4.dp),
                                color = colors.onPrimaryContainer, trackColor = colors.onPrimaryContainer.copy(alpha = 0.14f),
                                gapSize = 0.dp, drawStopIndicator = {},
                            )
                        }
                        if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            if (state.battery.all { it == null }) {
                Text(when (state.link) {
                    Link.Connected -> "Waiting for battery levels…"
                    Link.NoDevice, Link.Choose -> "Choose your buds to see their battery levels."
                    else -> "Battery levels appear when your buds connect."
                },
                    style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

/** A slider that only reports when the finger lifts, snapped to whole steps. */
@Composable
private fun StepSlider(label: String, value: Int, lo: Int, hi: Int, enabled: Boolean, onSet: (Int) -> Unit) {
    var pos by remember(value) { mutableFloatStateOf(value.toFloat()) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.width(52.dp))
        Slider(
            value = pos,
            onValueChange = { pos = it },
            onValueChangeFinished = { onSet(pos.roundToInt()) },
            valueRange = lo.toFloat()..hi.toFloat(),
            steps = (hi - lo - 1).coerceAtLeast(0),
            enabled = enabled,
            modifier = Modifier.weight(1f),
        )
        val v = pos.roundToInt()
        Muted(if (v > 0) "+$v" else "$v", Modifier.width(32.dp).padding(start = 8.dp))
    }
}

@Composable
private fun ActionPicker(label: String, current: Int?, enabled: Boolean, modifier: Modifier, onPick: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val text = Protocol.ACTIONS.firstOrNull { it.first == current }?.second ?: "—"
    ExposedDropdownMenuBox(expanded = open, onExpandedChange = { if (enabled) open = it }, modifier = modifier) {
        OutlinedTextField(
            value = text, onValueChange = {}, readOnly = true, enabled = enabled, singleLine = true,
            label = { Text(label) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = open) },
            textStyle = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.menuAnchor(MenuAnchorType.PrimaryNotEditable, enabled).fillMaxWidth(),
        )
        ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            Protocol.ACTIONS.forEach { (code, name) ->
                DropdownMenuItem(text = { Text(name) }, onClick = { open = false; onPick(code) })
            }
        }
    }
}

@Composable
fun BudsScreen(s: BudsState, link: BudsLink, askPermission: () -> Unit) {
    val on = s.link == Link.Connected
    val ctx = LocalContext.current
    var confirmBoost by remember { mutableStateOf(false) }
    var confirmFind by remember { mutableStateOf(false) }
    var ringing by remember { mutableStateOf(false) }
    var deleteEq by remember { mutableStateOf<Protocol.CustomEq?>(null) }
    var cycleNote by remember { mutableStateOf("") }
    var showCycleModes by rememberSaveable { mutableStateOf(false) }
    var eqNote by remember { mutableStateOf("") }
    var eqName by remember { mutableStateOf("") }
    var profiles by remember { mutableStateOf(Profiles.load(ctx)) }
    var newProfile by remember { mutableStateOf("") }
    var autoPause by remember { mutableStateOf(Prefs.autoPause(ctx)) }
    var resumeAfterBoth by remember { mutableStateOf(Prefs.resumeAfterBoth(ctx)) }
    androidx.lifecycle.compose.LifecycleResumeEffect(Unit) {
        val job = kotlinx.coroutines.MainScope().launch {
            while (true) { link.refreshControls(); kotlinx.coroutines.delay(15_000) }
        }
        onPauseOrDispose { job.cancel() }
    }
    LaunchedEffect(ringing) {
        if (ringing) { kotlinx.coroutines.delay(30_000); link.findBuds(false); ringing = false }
    }

    var picking by rememberSaveable { mutableStateOf(false) }
    if (picking || s.link == Link.Choose || s.link == Link.NoDevice) {
        BudsPicker(link, canCancel = picking && s.link != Link.Choose) { address ->
            picking = false
            if (address != null && address != s.address) link.select(address)
        }
        return
    }

    val destinations = listOf("Buds", "Sound", "Settings")
    var page by rememberSaveable { mutableStateOf(0) }
    val scrollPositions = listOf(rememberLazyListState(), rememberLazyListState(), rememberLazyListState())
    Column(
        modifier = Modifier.fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
            .statusBarsPadding().imePadding(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LazyColumn(
            modifier = Modifier.weight(1f).widthIn(max = 680.dp).fillMaxWidth(),
            state = scrollPositions[page],
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item(key = "deviceHeader") {
                DeviceHeader(s, onConnect = { link.connectNow() }, onAllow = askPermission)
            }
            if (page == 0) {
                val untested = s.productId != null && Protocol.testedModel(s.productId) == null
                if (untested) item(key = "untested") {
                    Section("These buds aren't tested yet") {
                        Muted("Controls they don't have will do nothing. You can help add full support: make a device report and send it with a request.")
                        OutlinedButton(onClick = { page = 2 }) { Text("Help add support") }
                    }
                }
                item(key = "battery") { BatterySummary(s) }
                item(key = "noise") {
                    Section("Noise control") {
                        val modes = listOf(Anc.OFF to "Off", Anc.TRANSPARENCY to "Transparency", Anc.ON to "Noise cancelling")
                        val short = mapOf(Anc.ON to "Noise cancel")
                        val selectMode: (Int) -> Unit = { link.setAnc(it) }
                        BoxWithConstraints(Modifier.fillMaxWidth()) {
                            if (maxWidth / LocalDensity.current.fontScale < 300.dp) {
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    modes.forEach { (code, label) ->
                                        FilterChip(selected = s.anc == code, enabled = on,
                                            onClick = { selectMode(code) }, label = { Text(label) })
                                    }
                                }
                            } else {
                                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().alpha(if (on) 1f else 0.52f)) {
                                    modes.forEachIndexed { i, (code, label) ->
                                        SegmentedButton(
                                            selected = s.anc == code, onClick = { selectMode(code) }, enabled = on,
                                            shape = SegmentedButtonDefaults.itemShape(i, modes.size),
                                            icon = {},
                                            label = { Text(short[code] ?: label, textAlign = TextAlign.Center, fontSize = 13.sp) },
                                        )
                                    }
                                }
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth()
                                .clickable(role = Role.Button) { showCycleModes = !showCycleModes }
                                .semantics { stateDescription = if (showCycleModes) "Expanded" else "Collapsed" }
                                .heightIn(min = 48.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text("Press-and-hold modes", Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                            val angle by animateFloatAsState(if (showCycleModes) 180f else 0f, label = "Expand modes")
                            Icon(painterResource(R.drawable.ic_expand), contentDescription = null,
                                modifier = Modifier.size(22.dp).rotate(angle))
                        }
                        if (showCycleModes) {
                            Muted("Choose at least two modes to cycle through.")
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                modes.forEach { (code, label) ->
                                    FilterChip(
                                        selected = s.ancCycle and code != 0, enabled = on, label = { Text(label) },
                                        onClick = {
                                            val mask = s.ancCycle xor code
                                            if (Integer.bitCount(mask) < 2) cycleNote = "Pick at least two modes for press and hold."
                                            else { cycleNote = ""; link.setAncCycle(mask) }
                                        },
                                    )
                                }
                            }
                            if (cycleNote.isNotEmpty()) Muted(cycleNote, size = 12)
                        }
                    }
                }
                item(key = "history") {
                    Section("Battery history") { HistoryChart(s.battery) }
                }
            }
            if (page == 1) {
                item(key = "sound") {
                    Section("Sound tuning") {
                        SwitchRow("Dynamic audio", s.dynamicAudio == true, on) { link.setMisc(Misc.DYNAMIC_AUDIO, it) }
                        if (s.dynamicAudio == true) {
                            listOf("Low", "Mid", "High").forEachIndexed { i, label ->
                                val d = s.dynamic[i] ?: Protocol.DynSlider(0, -5, 5)
                                StepSlider(label, d.value, d.lo, d.hi, on) { link.setDynamicBand(i + 1, it) }
                            }
                        } else {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Protocol.EQ_PRESETS.forEach { (code, label) ->
                                    FilterChip(
                                        selected = s.eq == code, enabled = on, label = { Text(label) },
                                        onClick = {
                                            if (code == Protocol.EQ_CUSTOM) (s.customEqs.firstOrNull { it.active } ?: s.customEqs.firstOrNull())
                                                ?.let { link.setCustomEq(it, it.gains) }
                                                ?: run { eqNote = "No custom EQ yet. Type a name below and tap New." }
                                            else link.setEq(code)
                                        },
                                    )
                                }
                            }
                            val eq = s.customEqs.firstOrNull { it.active } ?: s.customEqs.firstOrNull()
                            LaunchedEffect(eq?.name) { eqName = eq?.name ?: "" }
                            if (s.eq == Protocol.EQ_CUSTOM || s.customEqs.isEmpty()) {
                                if (s.customEqs.size > 1) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    s.customEqs.forEach { c ->
                                        FilterChip(selected = c == eq, enabled = on, label = { Text(c.name) },
                                            onClick = { link.setCustomEq(c, c.gains) })
                                    }
                                }
                                OutlinedTextField(eqName, { eqName = it.take(32) }, Modifier.fillMaxWidth(), enabled = on,
                                    singleLine = true, label = { Text("Custom EQ name") })
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    if (eq != null) TextButton(onClick = { if (eqName.isNotBlank()) link.renameCustomEq(eq, eqName.trim()) }, enabled = on) { Text("Rename") }
                                    TextButton(onClick = {
                                        link.addCustomEq(eqName.trim().ifEmpty { "Custom${s.customEqs.size + 1}" }, List(6) { 0 })
                                    }, enabled = on) { Text("New") }
                                    if (eq != null) TextButton(onClick = { deleteEq = eq }, enabled = on) { Text("Delete") }
                                }
                            }
                            if (s.eq == Protocol.EQ_CUSTOM && eq != null) {
                                Muted("${eq.name} (dB)", size = 12)
                                Protocol.CUSTOM_EQ_FREQS.forEachIndexed { i, f ->
                                    val label = if (f >= 1000) "${f / 1000}k" else "$f"
                                    StepSlider(label, eq.gains.getOrElse(i) { 0 }, eq.lo, eq.hi, on) { v ->
                                        link.setCustomEq(eq, eq.gains.toMutableList().also { it[i] = v })
                                    }
                                }
                            }
                        }
                        if (eqNote.isNotEmpty() && s.customEqs.isEmpty()) Muted(eqNote, size = 12)
                        SwitchRow("Volume enhancer", s.volumeBoost == true, on) {
                            if (it) confirmBoost = true else link.setVolumeBoost(false)
                        }
                    }
                }
                item(key = "profiles") {
                    Section("Profiles") {
                        Muted("Apply saved settings here, from the app shortcut, or through automation.")
                        profiles.forEach { p ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Column(Modifier.weight(1f)) {
                                    Text(p.name)
                                    Muted(p.describe().ifEmpty { "No changes" }, size = 12)
                                }
                                TextButton(onClick = { Profiles.apply(link, p) }, enabled = on) { Text("Apply") }
                                TextButton(onClick = {
                                    profiles = profiles - p
                                    Profiles.save(ctx, profiles)
                                }) { Text("Remove") }
                            }
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(newProfile, { newProfile = it.take(24) }, Modifier.weight(1f), singleLine = true,
                                label = { Text("Save current settings as…") })
                            Spacer(Modifier.width(8.dp))
                            TextButton(onClick = {
                                val name = newProfile.trim()
                                if (name.isNotEmpty()) {
                                    profiles = profiles.filterNot { it.name.equals(name, true) } + Profile.from(name, s)
                                    Profiles.save(ctx, profiles)
                                    newProfile = ""
                                }
                            }, enabled = on && newProfile.isNotBlank()) { Text("Save") }
                        }
                    }
                }
            }
            if (page == 2) {
                item(key = "yourBuds") {
                    Section("Your buds") {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(s.name.ifEmpty { "realme Buds" })
                                s.productId?.let { id ->
                                    val tested = if (Protocol.testedModel(id) != null) "tested" else "not tested yet"
                                    Muted("Model ID %06X · $tested".format(id), size = 12)
                                }
                            }
                            OutlinedButton(onClick = { picking = true }) { Text("Change buds") }
                        }
                    }
                }
                item(key = "touch") {
                    Section("Touch controls") {
                        Protocol.GESTURES.forEach { (gesture, label) ->
                            Text(label, style = MaterialTheme.typography.titleSmall)
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                ActionPicker("Left", s.gestures[Protocol.SIDE_LEFT to gesture], on, Modifier.weight(1f)) {
                                    link.setGesture(Protocol.SIDE_LEFT, gesture, it)
                                }
                                ActionPicker("Right", s.gestures[Protocol.SIDE_RIGHT to gesture], on, Modifier.weight(1f)) {
                                    link.setGesture(Protocol.SIDE_RIGHT, gesture, it)
                                }
                            }
                        }
                    }
                }
                item(key = "preferences") {
                    Section("Playback & preferences") {
                        SwitchRow("Game mode", s.gameMode == true, on) { link.setMisc(Misc.GAME_MODE, it) }
                        SwitchRow("Dual-device connection", s.multipoint == true, on) { link.setMisc(Misc.MULTIPOINT, it) }
                        if (s.windNoise != null) SwitchRow("Wind noise reduction", s.windNoise == true, on) { link.setMisc(Misc.WIND_NOISE, it) }
                        SwitchRow("Pause music when a bud goes in the case", autoPause, true) {
                            autoPause = it
                            Prefs.setAutoPause(ctx, it)
                        }
                        Box(Modifier.padding(start = 16.dp)) {
                            SwitchRow("Also resume after both buds were in the case", resumeAfterBoth, autoPause) {
                                resumeAfterBoth = it
                                Prefs.setResumeAfterBoth(ctx, it)
                            }
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Button(onClick = { if (ringing) { link.findBuds(false); ringing = false } else confirmFind = true }, enabled = on) {
                                Text(if (ringing) "Stop ringing" else "Find my buds")
                            }
                            Spacer(Modifier.width(12.dp))
                            Muted("Plays a loud tone from the buds", size = 12)
                        }
                    }
                }
                item(key = "devices") {
                    Section("Remembered devices") {
                        if (s.devices.isEmpty()) Muted(if (on) "The buds haven’t reported any devices." else "Connect your buds to see their paired devices.")
                        s.devices.forEach { d ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Box(Modifier.size(8.dp).background(if (d.connected) Ok else MaterialTheme.colorScheme.outline, CircleShape))
                                Spacer(Modifier.width(10.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(d.name + if (d.thisDevice) "  (this phone)" else "")
                                    Muted("${d.mac} · ${if (d.connected) "connected" else "not connected"}", size = 11)
                                }
                            }
                        }
                    }
                }
                item(key = "support") { SupportSection(s, link) }
                item(key = "updates") { UpdatesSection() }
                if (s.firmware.isNotEmpty()) item(key = "firmware") {
                    Muted("Firmware ${s.firmware}", Modifier.fillMaxWidth(), size = 12)
                }
            }
        }
        NavigationBar {
            destinations.forEachIndexed { index, label ->
                val icon = when (index) {
                    0 -> R.drawable.ic_earbuds
                    1 -> R.drawable.ic_levels
                    else -> R.drawable.ic_tune
                }
                NavigationBarItem(
                    selected = page == index, onClick = { page = index },
                    icon = { Icon(painterResource(icon), contentDescription = null) },
                    label = { Text(label) },
                )
            }
        }
    }

    if (confirmFind) {
        AlertDialog(
            onDismissRequest = { confirmFind = false },
            title = { Text("Find my buds") },
            text = { Text("The buds will play a loud tone for up to 30 seconds. Take them out of your ears first.") },
            confirmButton = { Button(onClick = { confirmFind = false; link.findBuds(true); ringing = true }) { Text("Ring") } },
            dismissButton = { TextButton(onClick = { confirmFind = false }) { Text("Cancel") } },
        )
    }
    deleteEq?.let { e ->
        AlertDialog(
            onDismissRequest = { deleteEq = null },
            title = { Text("Delete custom EQ") },
            text = { Text("Delete \"${e.name}\" from the buds?") },
            confirmButton = { Button(onClick = { deleteEq = null; link.deleteCustomEq(e) }) { Text("Delete") } },
            dismissButton = { TextButton(onClick = { deleteEq = null }) { Text("Cancel") } },
        )
    }
    if (confirmBoost) {
        AlertDialog(
            onDismissRequest = { confirmBoost = false },
            title = { Text("Volume enhancer") },
            text = { Text("Listening at high volume can damage your hearing. Turn it on anyway?") },
            confirmButton = { Button(onClick = { confirmBoost = false; link.setVolumeBoost(true) }) { Text("Turn on") } },
            dismissButton = { TextButton(onClick = { confirmBoost = false }) { Text("Cancel") } },
        )
    }
}

/** Left/right battery over the last day or week, drawn as step lines from the stored history. */
@Composable
private fun HistoryChart(battery: List<Protocol.Battery?>) {
    val ctx = LocalContext.current
    var hours by rememberSaveable { mutableStateOf(24) }
    val samples = remember(battery, hours) { History.load(ctx, hours * 3600L) }
    val right = MaterialTheme.colorScheme.primary
    val grid = MaterialTheme.colorScheme.outlineVariant
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            FilterChip(selected = hours == 24, onClick = { hours = 24 }, label = { Text("24 h") })
            Spacer(Modifier.width(6.dp))
            FilterChip(selected = hours == 168, onClick = { hours = 168 }, label = { Text("7 d") })
        }
        if (samples.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(10.dp, 3.dp).background(Ok))
            Muted(" Left  ")
            Box(Modifier.size(10.dp, 3.dp).background(right))
            Muted(" Right")
        }
    }
    if (samples.isEmpty()) {
        Muted("No readings in this period. Battery levels are recorded while the buds are connected.")
        return
    }
    Box(Modifier.fillMaxWidth().height(80.dp), contentAlignment = Alignment.Center) {
        val end = System.currentTimeMillis() / 1000
        val span = hours * 3600f
        Canvas(Modifier.fillMaxSize()) {
            drawLine(grid, androidx.compose.ui.geometry.Offset(0f, size.height / 2),
                androidx.compose.ui.geometry.Offset(size.width, size.height / 2), 1f)
            listOf(0 to Ok, 1 to right).forEach { (index, color) ->
                val path = Path()
                var started = false
                var lastY = 0f
                samples.forEach { sample ->
                    val level = sample.levels[index]
                    val x = ((sample.t - (end - span)) / span * size.width).coerceIn(0f, size.width)
                    if (level == null) { started = false; return@forEach }
                    val y = size.height * (1 - level / 100f)
                    if (!started) path.moveTo(x, y) else { path.lineTo(x, lastY); path.lineTo(x, y) }
                    started = true
                    lastY = y
                }
                if (started) path.lineTo(size.width, lastY)
                drawPath(path, color, style = Stroke(width = 4f))
            }
        }
    }
}

/** "Check for updates": asks GitHub only when tapped, verifies the download, then opens Android's installer. */
@Composable
private fun UpdatesSection() {
    val ctx = LocalContext.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val current = remember { Updater.currentVersion(ctx) }
    var status by remember { mutableStateOf("") }
    var available by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    Section("Updates") {
        Text("Buds Control $current")
        if (status.isNotEmpty()) Muted(status, size = 12)
        val latest = available
        if (latest == null) {
            Button(enabled = !busy, onClick = {
                busy = true
                status = "Checking…"
                scope.launch {
                    status = try {
                        val v = Updater.latest()
                        if (Updater.isNewer(v, current)) { available = v; "Version $v is available." } else "You're up to date."
                    } catch (e: Exception) {
                        "Couldn't check for updates: ${e.message ?: "no connection"}."
                    }
                    busy = false
                }
            }) { Text("Check for updates") }
        } else {
            Button(enabled = !busy, onClick = {
                if (!Updater.ensureInstallAllowed(ctx)) {
                    status = "Allow Buds Control to install updates, then tap Update again."
                    return@Button
                }
                busy = true
                status = "Downloading $latest…"
                scope.launch {
                    try {
                        val apk = Updater.download(ctx, latest)
                        status = "Downloaded and verified. Confirm the install."
                        Updater.install(ctx, apk)
                    } catch (e: Exception) {
                        status = "Update failed: ${e.message ?: "unknown error"}."
                    }
                    busy = false
                }
            }) { Text("Update to $latest") }
        }
    }
}

/**
 * Pick the buds to control: paired buds connected right now first. [onDone] gets the chosen
 * address, or null for Cancel.
 */
@Composable
private fun BudsPicker(link: BudsLink, canCancel: Boolean, onDone: (String?) -> Unit) {
    val ctx = LocalContext.current
    var showAll by rememberSaveable { mutableStateOf(false) }
    var devices by remember { mutableStateOf(link.pairedDevices(showAll)) }
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(showAll) {
        while (true) {
            devices = link.pairedDevices(showAll)
            if (selected == null) selected = devices.firstOrNull { it.connected && Protocol.looksLikeBuds(it.name) }?.address
            kotlinx.coroutines.delay(3_000)
        }
    }
    LazyColumn(
        modifier = Modifier.fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item {
            Text("Choose your buds", Modifier.padding(top = 8.dp).semantics { heading() },
                style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
        }
        item {
            Section("Paired with this phone") {
                Muted("Pick the earbuds Buds Control should use. Buds that are connected right now are listed first.")
                if (devices.isEmpty()) {
                    Text(if (showAll) "No Bluetooth devices are paired with this phone."
                        else "No realme, OPPO or OnePlus buds are paired with this phone. Pair them in Bluetooth settings first.")
                }
                devices.forEach { d ->
                    val kind = when {
                        Protocol.testedName(d.name) -> "Tested"
                        Protocol.looksLikeBuds(d.name) -> "Not tested yet"
                        else -> "Other Bluetooth device"
                    }
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp)
                            .selectable(selected == d.address, role = Role.RadioButton) { selected = d.address },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = selected == d.address, onClick = null)
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(d.name)
                            Muted("${if (d.connected) "Connected" else "Paired, not connected"} · $kind", size = 12)
                        }
                        Box(Modifier.size(8.dp).background(if (d.connected) Ok else MaterialTheme.colorScheme.outline, CircleShape))
                    }
                }
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp)
                        .toggleable(showAll, role = Role.Checkbox) { showAll = it; selected = null },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = showAll, onCheckedChange = null)
                    Spacer(Modifier.width(12.dp))
                    Text("Show all paired devices (for renamed buds)")
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(enabled = selected != null, onClick = { onDone(selected) }) { Text("Use these buds") }
                    OutlinedButton(onClick = {
                        ctx.startActivity(Intent(android.provider.Settings.ACTION_BLUETOOTH_SETTINGS))
                    }) { Text("Bluetooth settings") }
                    if (canCancel) TextButton(onClick = { onDone(null) }) { Text("Cancel") }
                }
            }
        }
        item {
            Section("Other buds") {
                Muted("Buds Control is tested with the realme Buds T310. Other realme, OPPO and OnePlus buds often use the same controls, so try yours. If something doesn't work, Settings can make a report for a support request.")
            }
        }
    }
}

/** Device report for buds that aren't tested yet, plus how to ask for support. */
@Composable
private fun SupportSection(s: BudsState, link: BudsLink) {
    val ctx = LocalContext.current
    var report by rememberSaveable { mutableStateOf("") }
    var status by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    fun open(url: String) = runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
    fun copy(): Boolean = runCatching {
        ctx.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Buds Control device report", report))
    }.isSuccess
    Section("Support for new buds") {
        Muted("For buds that aren't tested yet: make a device report and attach it to a request on GitHub. The report only reads from the buds, and leaves out Bluetooth addresses and device names.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(enabled = s.link == Link.Connected && !busy, onClick = {
                busy = true
                status = "Reading the buds. This takes up to a minute and changes nothing on them."
                val main = android.os.Handler(android.os.Looper.getMainLooper())
                link.probe(Report.requests()) { results ->
                    val st = link.state.value
                    val text = Report.format(
                        Report.Info(Updater.currentVersion(ctx), "Android", st.name, st.firmware, st.productId),
                        results, st.address,
                    )
                    main.post { report = text; busy = false; status = "Done. Check it, then share it or open a request." }
                }
            }) { Text(if (busy) "Reading the buds…" else "Create device report") }
            OutlinedButton(onClick = { open(Report.GUIDE_URL) }) { Text("How to request support") }
        }
        if (status.isNotEmpty()) Muted(status, size = 12)
        if (report.isNotEmpty()) {
            Surface(shape = RoundedCornerShape(12.dp), color = MaterialTheme.colorScheme.surfaceContainerHighest) {
                SelectionContainer {
                    Text(report, Modifier.padding(12.dp).heightIn(max = 260.dp), fontFamily = FontFamily.Monospace, fontSize = 11.sp)
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = {
                    if (copy()) status = "The report is copied. Paste it into the request form."
                    open(Report.ISSUE_URL)
                }) { Text("Open a request") }
                OutlinedButton(onClick = {
                    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, report)
                    ctx.startActivity(Intent.createChooser(send, "Share device report"))
                }) { Text("Share") }
                TextButton(onClick = { if (copy()) status = "Copied." }) { Text("Copy") }
            }
        }
        Muted("To capture what the official app sends (needed for new features), turn on \"Bluetooth HCI snoop log\" in Developer options. The guide explains each step.", size = 12)
        TextButton(onClick = {
            runCatching { ctx.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS)) }
                .onFailure { status = "Developer options are off. Turn them on first: see the guide." }
        }) { Text("Open Developer options") }
    }
}
