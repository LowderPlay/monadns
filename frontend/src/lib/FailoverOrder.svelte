<script lang="ts">
	import Plus from "@lucide/svelte/icons/plus";
	import X from "@lucide/svelte/icons/x";
	import { Button } from "$lib/components/ui/button";
	import { NativeSelect } from "$lib/components/ui/native-select";
	import type { InterfaceConfig } from "./api";

	let { order = $bindable(), interfaces }: { order: string[]; interfaces: InterfaceConfig[] } =
		$props();
</script>

<div class="space-y-3">
	<div class="flex items-center justify-between gap-2">
		<h2>Failover order</h2>
		<Button variant="outline" onclick={() => order.push("")}><Plus />Add target</Button>
	</div>
	<p class="hint">
		The first healthy interface in this order takes over when the preferred path fails.
	</p>
	{#each order as _, i}
		<div class="flex items-center gap-3">
			<span class="text-muted-foreground tabular-nums">{i + 1}.</span>
			<NativeSelect aria-label="Failover target {i + 1}" bind:value={order[i]}>
				<option value="">Select interface</option>
				{#each interfaces as target}<option value={target.name}>{target.name}</option>{/each}
			</NativeSelect>
			<Button
				size="icon"
				variant="ghost"
				aria-label="Remove target {i + 1}"
				onclick={() => order.splice(i, 1)}
			>
				<X />
			</Button>
		</div>
	{/each}
</div>
