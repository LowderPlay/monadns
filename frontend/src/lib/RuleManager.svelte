<script lang="ts" generics="T extends { interface: string | null; }">
import type { Snippet } from "svelte";
import { onMount, untrack } from "svelte";
import InterfaceSelect from "./InterfaceSelect.svelte";
import { createPolicyManager } from "./policyManager.svelte";

interface Props {
	title: string;
	addLabel: string;
	emptyMessage: string;
	fetchData: () => Promise<T[]>;
	addEntity: (entity: T) => Promise<unknown>;
	removeEntity: (id: string) => Promise<unknown>;
	initialNewEntity: T;
	idField: keyof T;
	idLabel: string;
	// Snippets for customization
	extraFields?: Snippet<[{ entity: T }]>;
	extraHeaders?: Snippet;
	extraCells?: Snippet<[{ entity: T }]>;
}

let {
	title,
	addLabel,
	emptyMessage,
	fetchData,
	addEntity,
	removeEntity,
	initialNewEntity,
	idField,
	idLabel,
	extraFields,
	extraHeaders,
	extraCells,
}: Props = $props();

let newEntity = $state<T>(untrack(() => ({ ...initialNewEntity })));

const { view, saving, loadData, add, remove, updateInterface } = createPolicyManager<T>({
	title: () => title,
	key: itemKey,
	fetch: () => fetchData(),
	save: (item) => addEntity(item),
});

onMount(loadData);

async function addItem() {
	if (!newEntity[idField]) return;
	await add(newEntity, () => {
		newEntity = { ...initialNewEntity };
	});
}

async function deleteItem(id: string) {
	if (!confirm(`Remove ${id}?`)) return;
	await remove(() => removeEntity(id));
}

function itemKey(item: T) {
	return String(item[idField] ?? "");
}

function interfaceSelectId(item: T) {
	return `interface_${itemKey(item).replace(/[^a-zA-Z0-9_-]/g, "_")}`;
}
</script>

<div class="space-y-6">
  <h2 class="text-xl font-bold border-b border-zinc-800 pb-2">{title}s</h2>

  {#if view.error}
    <div class="bg-red-900/20 text-red-400 p-4 border border-red-800">
      {view.error}
      <button onclick={() => view.error = null} class="ml-2 underline text-sm">Dismiss</button>
    </div>
  {/if}

  <!-- Add New Rule Form -->
  <div class="bg-zinc-900 p-4 border border-zinc-800 space-y-4">
    <h3 class="text-lg font-bold">Add new {title.toLowerCase()}</h3>
    <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-5 gap-4 items-end">
      <div class="flex flex-col gap-1 lg:col-span-2">
        <label for="rule_entity" class="text-sm text-zinc-400 font-bold">{title}</label>
        <input id="rule_entity" bind:value={newEntity[idField]} placeholder="Enter {title.toLowerCase()}..." class="bg-zinc-950 border border-zinc-700 p-2 focus:outline-none focus:border-zinc-500 h-10" />
      </div>

      <InterfaceSelect config={view.config}
        value={newEntity.interface} 
        onchange={(val) => { newEntity.interface = val; }}
      />
      {#if extraFields}
        {@render extraFields({ entity: newEntity })}
      {/if}

      <button onclick={addItem} disabled={view.adding} class="bg-white text-black px-4 py-2 font-bold hover:bg-zinc-200 disabled:bg-zinc-600 transition-colors uppercase text-xs tracking-widest h-10">
        {view.adding ? 'Adding...' : addLabel}
      </button>
    </div>
  </div>

  <!-- Rules Table -->
  <div class="overflow-x-auto">
    <table class="w-full border-collapse text-left">
      <thead>
        <tr class="border-b border-zinc-800">
          <th class="p-2 text-zinc-400 font-bold uppercase text-xs tracking-wider">{idLabel}</th>
          <th class="p-2 text-zinc-400 font-bold uppercase text-xs tracking-wider text-center">Interface</th>
          
          {#if extraHeaders}
            {@render extraHeaders()}
          {/if}

          <th class="p-2 text-zinc-400 font-bold uppercase text-xs tracking-wider text-right">Actions</th>
        </tr>
      </thead>
      <tbody>
        {#each view.items as item}
          <tr class="border-b border-zinc-900 hover:bg-zinc-900/50">
            <td class="p-2 tracking-tight font-mono">{item[idField]}</td>
            <td class="p-2 text-center text-sm font-mono text-zinc-400 min-w-40">
              <InterfaceSelect config={view.config}
                id={interfaceSelectId(item)}
                value={item.interface}
                onchange={(val) => updateInterface(item, val)}
                showLabel={false}
                compact
                disabled={saving.has(itemKey(item))}
              />
            </td>
            
            {#if extraCells}
              {@render extraCells({ entity: item })}
            {/if}

            <td class="p-2 text-right">
              <button onclick={() => deleteItem(itemKey(item))} class="text-red-500 hover:text-red-400 font-bold text-xs uppercase tracking-widest transition-colors">Delete</button>
            </td>
          </tr>
        {/each}
        {#if view.items.length === 0 && !view.loading}
          <tr>
            <td colspan="4" class="p-12 text-center text-zinc-600 italic tracking-wide">{emptyMessage}</td>
          </tr>
        {/if}
      </tbody>
    </table>
  </div>
</div>
