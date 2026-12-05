import { useCallback, useEffect, useState } from "react";
import { useToast } from "../../app/toast";
import { barSettings, type BarPresetEntry, type BarSettingsRequest, type BarSettingsStatus } from "../../bar/api";
import { presetValues, type PresetValues } from "../../bar/preset";

export interface BarLook {
  name: string;
  readOnly: boolean;
  values: PresetValues;
}

export function activeLook(status: BarSettingsStatus | null): BarLook | null {
  if (!status) return null;
  const name = status.preset ?? "Default";
  const entry: BarPresetEntry | undefined = status.presets?.find((preset) => preset.name === name);
  return { name, readOnly: entry?.readOnly ?? name === "Default", values: presetValues(entry?.values) };
}

export function useBarSettings(onChanged: () => void = () => {}) {
  const toast = useToast();
  const [status, setStatus] = useState<BarSettingsStatus | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let gone = false;
    barSettings().then((next) => { if (!gone) setStatus(next); }).catch(() => {});
    return () => { gone = true; };
  }, []);
  const save = useCallback((request: BarSettingsRequest) => {
    setBusy(true);
    return barSettings(request)
      .then((next) => { setStatus(next); onChanged(); })
      .catch((error: unknown) => toast(String(error), "warn"))
      .finally(() => setBusy(false));
  }, [onChanged, toast]);
  return { status, busy, save, look: activeLook(status) };
}
