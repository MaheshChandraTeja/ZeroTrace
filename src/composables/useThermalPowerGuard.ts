

import { computed, reactive, readonly } from 'vue';
import { useIpc } from './useIpc';

export interface ThermalSample {
  deviceId: string;
  
  tempC?: number;
  
  flags?: string[];
  
  ts?: number;
}

export interface PowerSample {
  
  onAc?: boolean;
  
  batteryPct?: number;
  ts?: number;
}

export interface GuardOptions {
  
  maxTempC?: number;
  
  requireAc?: boolean;
  
  minBatteryPct?: number;
  
  blockOnHealthFlag?: boolean;
}

export function useThermalPowerGuard(opts?: GuardOptions) {
  const { on } = useIpc();

  const state = reactive({
    thermals: new Map<string, ThermalSample>(),
    power: { onAc: true, batteryPct: 100 } as PowerSample,
    started: false,
  });

  const cfg: Required<GuardOptions> = {
    maxTempC: opts?.maxTempC ?? 65,
    requireAc: opts?.requireAc ?? false,
    minBatteryPct: opts?.minBatteryPct ?? 40,
    blockOnHealthFlag: opts?.blockOnHealthFlag ?? true,
  };

  if (!state.started) {
    state.started = true;
    void on('EVENT_THERMALS', (payload: ThermalSample | ThermalSample[]) => {
      const list = Array.isArray(payload) ? payload : [payload];
      for (const s of list) {
        if (!s?.deviceId) continue;
        state.thermals.set(s.deviceId, { ...s, ts: Date.now() });
      }
    });
    void on('EVENT_POWER', (p: PowerSample) => {
      state.power = { ...p, ts: Date.now() };
    });
  }

  
  const reasons = computed<string[]>(() => {
    const out: string[] = [];
    for (const s of state.thermals.values()) {
      if (typeof s.tempC === 'number' && s.tempC > cfg.maxTempC) {
        out.push('guard.thermal.too_hot');
        break;
      }
      if (cfg.blockOnHealthFlag && (s.flags?.length ?? 0) > 0) {
        out.push('guard.health.flagged');
        break;
      }
    }
    if (cfg.requireAc && !state.power.onAc) {
      out.push('guard.power.ac_required');
    } else if (!state.power.onAc && typeof state.power.batteryPct === 'number' && state.power.batteryPct < cfg.minBatteryPct) {
      out.push('guard.power.low_battery');
    }
    return out;
  });

  
  const canRun = computed<boolean>(() => reasons.value.length === 0);

  return {
    canRun,
    reasons,
    power: readonly(state.power),
    thermals: readonly(state.thermals),
    config: cfg,
  };
}

