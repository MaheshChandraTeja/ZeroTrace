

import { z } from 'zod';
import type { AdaptiveProfile, ErasePass, ErasePlan, PassPattern, ScheduleItem, SettingsPayload } from '../ipc/types';



export const zI18nErrorMap: z.ZodErrorMap = (issue) => {
  const base: Record<string, string> = {
    invalid_type: 'errors.validation.invalid_type',
    too_small: 'errors.validation.too_small',
    too_big: 'errors.validation.too_big',
    custom: 'errors.validation.invalid',
  };
  return { message: base[issue.code] ?? 'errors.validation.invalid' };
};
z.setErrorMap(zI18nErrorMap);



export const PassPatternSchema: z.ZodType<PassPattern> = z.union([
  z.object({ kind: z.literal('ZERO') }),
  z.object({ kind: z.literal('ONES') }),
  z.object({ kind: z.literal('RANDOM') }),
  z.object({ kind: z.literal('BYTE'), value: z.number().int().min(0).max(255) }),
]);

export const ErasePassSchema: z.ZodType<ErasePass> = z.object({
  pattern: PassPatternSchema,
  verify_after: z.boolean().optional(),
});

export const ErasePlanSchema: z.ZodType<ErasePlan> = z.object({
  id: z.string().optional(),
  job_id: z.string().optional(),
  name: z.string().optional(),
  targets: z.array(
    z.object({
      id: z.string().optional(),
      kind: z.enum(['DEVICE', 'FILE', 'FOLDER']),
      path: z.string().min(1),
      len: z.number().int().nonnegative().optional(),
    }),
  ).min(1),
  passes: z.array(ErasePassSchema).min(1),
  chunk_size: z.number().int().positive().optional(),
  delete_after: z.boolean().optional(),
  verify_sample: z.object({
    count: z.number().int().positive(),
    sample_len: z.number().int().positive(),
  }).optional(),
});



export const VerifySampleSchema = z.object({
  kind: z.literal('SAMPLE'),
  count: z.number().int().positive(),
  sampleLen: z.number().int().positive(),
});
export const VerifyFullSchema = z.object({
  kind: z.literal('FULL'),
});
export const VerifyModeSchema = z.union([VerifySampleSchema, VerifyFullSchema]);



export const ScheduleSchema: z.ZodType<Omit<ScheduleItem, 'id' | 'last_tick_utc' | 'created_utc'>> = z.object({
  cron: z.string().min(1),
  job_id: z.string().min(1),
  enabled: z.boolean().default(true),
});



export const AdaptiveProfileSchema: z.ZodType<AdaptiveProfile> = z.object({
  id: z.string().min(1),
  label: z.string().min(1),
  engine_profile: z.string().min(1),
  options: z.record(z.any()),
  features: z.array(z.string()),
});

export const SettingsSchema: z.ZodType<SettingsPayload> = z.object({
  profiles: z.array(AdaptiveProfileSchema),
  complianceTargets: z.array(z.string()),
  ui: z.object({
    theme: z.enum(['dark', 'light']),
    compact: z.boolean(),
  }),
  safety: z.object({
    requireHoldToConfirm: z.boolean(),
    safeListPaths: z.array(z.string()),
  }),
});



export function safeParsePlan(input: unknown) {
  const res = ErasePlanSchema.safeParse(input);
  if (res.success) return { ok: true as const, data: res.data };
  return { ok: false as const, key: 'errors.validation.plan_invalid', issues: res.error.issues };
}

export function safeParseVerifyMode(input: unknown) {
  const res = VerifyModeSchema.safeParse(input);
  if (res.success) return { ok: true as const, data: res.data };
  return { ok: false as const, key: 'errors.validation.verify_invalid', issues: res.error.issues };
}

export function safeParseSchedule(input: unknown) {
  const res = ScheduleSchema.safeParse(input);
  if (res.success) return { ok: true as const, data: res.data };
  return { ok: false as const, key: 'errors.validation.schedule_invalid', issues: res.error.issues };
}

export function safeParseSettings(input: unknown) {
  const res = SettingsSchema.safeParse(input);
  if (res.success) return { ok: true as const, data: res.data };
  return { ok: false as const, key: 'errors.validation.settings_invalid', issues: res.error.issues };
}

