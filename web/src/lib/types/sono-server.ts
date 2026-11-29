import { z } from 'zod';

// Small validated subset of the existing GET /sonolus/info response.
// Preserve additional protocol fields without claiming to model the full SDK.
export const serverInfoSchema = z.looseObject({
  title: z.string(),
  description: z.string().optional(),
  buttons: z.array(z.looseObject({ type: z.string() })),
  configuration: z.looseObject({ options: z.array(z.unknown()) })
});
export type SonoServerInfo = z.infer<typeof serverInfoSchema>;
