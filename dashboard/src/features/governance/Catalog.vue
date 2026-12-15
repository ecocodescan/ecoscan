<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import catalog from '@/data/catalog.json';
import meta from '@/data/ruleMetadata.json';
defineProps<{ selected?: string[] }>();
defineEmits<{ toggle: [id: string] }>();
const text = ref(String(useRoute().query.rule || '')),
  family = ref(''),
  page = ref(0);
const families = [...new Set(catalog.map((r) => r.family))];
const items = computed(() =>
  catalog.filter(
    (r) =>
      (!family.value || r.family === family.value) &&
      [r.id, r.title, r.language, r.severity, r.fix]
        .join(' ')
        .toLowerCase()
        .includes(text.value.trim().toLowerCase())
  )
);
watch([text, family], () => (page.value = 0));
</script>
<template>
  <section class="panel">
    <h2>Rule catalog · CLI {{ meta.version }}</h2>
    <p>
      {{ meta.entries }} catalog entries · {{ meta.ids }} distinct IDs. Some entries are references
      or language variants.
    </p>
    <div class="toolbar">
      <label>Rule, language or severity<input v-model="text" type="search" /></label>
      <label
        >Family<select v-model="family">
          <option value="">All families</option>
          <option v-for="f in families" :key="f">{{ f }}</option>
        </select></label
      >
    </div>
    <p role="status">{{ items.length }} matches</p>
    <details v-for="(r, i) in items.slice(page * 20, page * 20 + 20)" :key="r.id + r.language + i">
      <summary>{{ r.id }} · {{ r.language }} · {{ r.title }}</summary>
      <label v-if="selected && !['GCI519', 'GCI520', 'GCI602'].includes(r.id)"
        ><input
          type="checkbox"
          :checked="selected.includes(r.id)"
          @change="$emit('toggle', r.id)"
        />
        Include {{ r.id }} in draft</label
      >
      <p>{{ r.family }} · {{ r.severity }} · {{ r.stage }}</p>
      <p>{{ r.fix }}</p>
      <p v-if="r.source">
        <a :href="r.source" target="_blank" rel="noopener noreferrer"
          >Public guidance for {{ r.id }}</a
        >
      </p>
      <template v-if="r.examples"
        ><h3>Pattern to review</h3>
        <pre>{{ r.examples[0] }}</pre>
        <h3>Alternative</h3>
        <pre>{{ r.examples[1] }}</pre>
      </template>
      <RouterLink :to="{ path: '/findings', query: { search: r.id } }">Related findings</RouterLink>
    </details>
    <div class="toolbar">
      <button :disabled="!page" @click="page--">Previous</button
      ><button :disabled="(page + 1) * 20 >= items.length" @click="page++">Next</button>
    </div>
  </section>
</template>
