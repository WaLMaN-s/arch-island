import type { BatteryState, BluetoothState, BrightnessState, MediaState, NetworkState, PrinterInfo, StoredNotification, SystemState, UsbDriveInfo, VolumeState } from '$lib/types';
import { tauriBridge } from '$lib/services/tauriBridge';
import { islandState } from './islandState.svelte';

class SystemStore {
  media = $state<MediaState | null>(null);
  battery = $state<BatteryState | null>(null);
  network = $state<NetworkState>({
    connected: false,
    network_type: 'disconnected',
    ssid: null,
    signal_percent: 0,
    ethernet_connected: false,
    wifi_enabled: true,
  });
  bluetooth = $state<BluetoothState>({ enabled: false, connected_device: null, devices: [] });
  airplaneMode = $state<boolean>(false);
  usbDrives = $state<UsbDriveInfo[]>([]);
  printers = $state<PrinterInfo[]>([]);
  notifications = $state<StoredNotification[]>([]);

  volume = $state<VolumeState>({ volume: 50, muted: false });
  mic = $state<VolumeState>({ volume: 50, muted: false });
  brightness = $state<BrightnessState>({ brightness: 50 });
  system = $state<SystemState>({
    cpu_percent: 0,
    ram_used_mb: 0,
    ram_total_mb: 0,
    ram_percent: 0,
    uptime_secs: 0,
  });

  currentTime = $state('');
  currentDate = $state('');

  private pollInterval: number | null = null;
  private timeInterval: number | null = null;
  private unlistenNotification: (() => void) | null = null;
  private unlistenHardware: (() => void) | null = null;
  private isRefreshing = false;
  private isHeavyRefreshing = false;
  private currentPollRateMs = 10000;

  init() {
    this.updateClock();
    // Only display HH:MM (no seconds), so 5s check is plenty & avoids 1s reactive churn
    this.timeInterval = window.setInterval(() => this.updateClock(), 5000);

    // Initial lightweight fetch + one-time printer/bluetooth check on startup
    this.refreshAll();
    this.refreshControlCenter();

    // Start in ultra-low-power idle polling (every 10s when tucked)
    this.currentPollRateMs = 10000;
    this.pollInterval = window.setInterval(() => this.refreshAll(), this.currentPollRateMs);

    // Listen for incoming system notifications
    tauriBridge.listenNotification((payload) => {
      islandState.triggerNotification(payload);

      const now = new Date();
      const timeStr = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
      const stored: StoredNotification = {
        ...payload,
        time: timeStr,
        timestamp: Date.now(),
      };
      // Prepend to notifications list, max 20 items
      this.notifications = [stored, ...this.notifications.filter(n => n.id !== payload.id)].slice(0, 20);
    }).then((unlisten) => {
      this.unlistenNotification = unlisten;
    });

    // Immediately refresh printers / USB drives on plug/unplug events
    tauriBridge.listenHardwareEvent((payload) => {
      if (payload.kind === 'printer') {
        this.refreshPrinters();
      } else if (payload.kind === 'usb') {
        tauriBridge.fetchUsbDrives().then((drives) => {
          this.usbDrives = drives;
        });
      }
    }).then((unlisten) => {
      this.unlistenHardware = unlisten;
    });
  }

  setPollingRate(ms: number) {
    if (this.currentPollRateMs === ms && this.pollInterval) return;
    this.currentPollRateMs = ms;
    if (this.pollInterval) clearInterval(this.pollInterval);
    this.pollInterval = window.setInterval(() => this.refreshAll(), ms);
  }

  destroy() {
    if (this.pollInterval) clearInterval(this.pollInterval);
    if (this.timeInterval) clearInterval(this.timeInterval);
    if (this.unlistenNotification) this.unlistenNotification();
    if (this.unlistenHardware) this.unlistenHardware();
  }

  private updateClock() {
    const now = new Date();
    const nextTime = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
    const nextDate = now.toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' });
    if (nextTime !== this.currentTime) this.currentTime = nextTime;
    if (nextDate !== this.currentDate) this.currentDate = nextDate;
  }

  async refreshAll() {
    if (this.isRefreshing) return;
    this.isRefreshing = true;

    try {
      // Lightweight poll for tucked & compact modes (battery is pure sysfs, 0 subprocesses!)
      if (islandState.mode !== 'expanded') {
        const [media, battery, network] = await Promise.all([
          tauriBridge.fetchMediaState(),
          tauriBridge.fetchBatteryState(),
          tauriBridge.fetchNetworkState(),
        ]);
        this.media = media;
        this.battery = battery;
        this.network = network;
        return;
      }

      // Expanded mode: update lightweight stats + live audio/brightness/system
      const [media, battery, network, volume, mic, brightness, system] = await Promise.all([
        tauriBridge.fetchMediaState(),
        tauriBridge.fetchBatteryState(),
        tauriBridge.fetchNetworkState(),
        tauriBridge.fetchVolumeState(),
        tauriBridge.fetchMicState(),
        tauriBridge.fetchBrightnessState(),
        tauriBridge.fetchSystemState(),
      ]);

      this.media = media;
      this.battery = battery;
      this.network = network;
      this.volume = volume;
      this.mic = mic;
      this.brightness = brightness;
      this.system = system;
    } finally {
      this.isRefreshing = false;
    }
  }

  /** Heavy CLI queries (bluetoothctl, lpstat, lsblk, rfkill) — fetched on-demand when Control Center opens or hardware changes */
  async refreshControlCenter() {
    if (this.isHeavyRefreshing) return;
    this.isHeavyRefreshing = true;
    try {
      const [volume, mic, brightness, system, bluetooth, airplaneMode, usbDrives, printers] = await Promise.all([
        tauriBridge.fetchVolumeState(),
        tauriBridge.fetchMicState(),
        tauriBridge.fetchBrightnessState(),
        tauriBridge.fetchSystemState(),
        tauriBridge.fetchBluetoothState(),
        tauriBridge.fetchAirplaneMode(),
        tauriBridge.fetchUsbDrives(),
        tauriBridge.fetchPrinters(),
      ]);
      this.volume = volume;
      this.mic = mic;
      this.brightness = brightness;
      this.system = system;
      this.bluetooth = bluetooth;
      this.airplaneMode = airplaneMode;
      this.usbDrives = usbDrives;
      this.printers = printers;
    } finally {
      this.isHeavyRefreshing = false;
    }
  }

  async fetchSystemData() {
    await Promise.all([this.refreshAll(), this.refreshControlCenter()]);
  }

  // User Actions
  async togglePlayPause() {
    await tauriBridge.mediaPlayPause();
    setTimeout(() => this.refreshMedia(), 150);
  }

  async nextTrack() {
    await tauriBridge.mediaNext();
    setTimeout(() => this.refreshMedia(), 250);
  }

  async prevTrack() {
    await tauriBridge.mediaPrevious();
    setTimeout(() => this.refreshMedia(), 250);
  }

  async seek(seconds: number) {
    await tauriBridge.mediaSeek(seconds);
    setTimeout(() => this.refreshMedia(), 100);
  }

  async setVol(val: number) {
    this.volume.volume = val;
    await tauriBridge.setVolume(val);
    islandState.showHud('volume', val);
  }

  async toggleMute() {
    this.volume.muted = !this.volume.muted;
    await tauriBridge.toggleMute();
    islandState.showHud('volume', this.volume.volume);
  }

  async setMicVol(val: number) {
    this.mic.volume = val;
    await tauriBridge.setMicVolume(val);
  }

  async toggleMicMute() {
    this.mic.muted = !this.mic.muted;
    await tauriBridge.toggleMicMute();
  }

  async setBright(val: number) {
    this.brightness.brightness = val;
    await tauriBridge.setBrightness(val);
    islandState.showHud('brightness', val);
  }

  async toggleBluetooth() {
    const next = !this.bluetooth.enabled;
    this.bluetooth.enabled = next;
    await tauriBridge.toggleBluetooth(next);
    setTimeout(() => this.refreshBluetooth(), 400);
  }

  async refreshBluetooth() {
    this.bluetooth = await tauriBridge.fetchBluetoothState();
  }

  async connectBluetooth(mac: string) {
    await tauriBridge.connectBluetooth(mac);
    await this.refreshBluetooth();
  }

  async disconnectBluetooth(mac: string) {
    await tauriBridge.disconnectBluetooth(mac);
    await this.refreshBluetooth();
  }

  dismissNotification(id: number) {
    this.notifications = this.notifications.filter(n => n.id !== id);
  }

  clearAllNotifications() {
    this.notifications = [];
  }

  async toggleAirplaneMode() {
    const next = !this.airplaneMode;
    this.airplaneMode = next;
    await tauriBridge.toggleAirplaneMode(next);
    setTimeout(() => this.refreshAll(), 400);
  }

  async openFileManager(path?: string) {
    await tauriBridge.openFileManager(path);
  }

  async openPrinterSettings() {
    await tauriBridge.openPrinterSettings();
  }

  async refreshPrinters() {
    this.printers = await tauriBridge.fetchPrinters();
  }

  private async refreshMedia() {
    this.media = await tauriBridge.fetchMediaState();
  }
}

export const systemStore = new SystemStore();

