import { ref } from 'vue';
export interface Policy {
  minScore: number;
  maxSci: number;
  maxEdr: number;
}
import { reactive } from 'vue';
export const demoPolicies = reactive<Record<string, Policy>>({
  '*': { minScore: 80, maxSci: 1.5, maxEdr: 5 }
});
export const demoPack = ref({ version: 'demo', ruleIds: ['ES-VUE-04', 'ES-RS-04'] });
export const demoTarget = ref({ annualKg: 12000, annualKwh: 80000 });
