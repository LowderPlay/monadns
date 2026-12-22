<script lang="ts">
	import { api, type DomainRule } from "./api";
	import RuleManager from "./RuleManager.svelte";
	import * as Table from "$lib/components/ui/table";
	import { Switch } from "$lib/components/ui/switch";

	const initialNewEntity: DomainRule = {
		domain: "",
		include_subdomains: true,
		interface: null,
	};
</script>

<RuleManager
	title="Domain rule"
	addLabel="Add domain"
	emptyMessage="No custom domain rules configured."
	fetchData={api.domains.all}
	addEntity={api.domains.save}
	removeEntity={api.domains.remove}
	{initialNewEntity}
	idField="domain"
	idLabel="Domain"
>
	{#snippet extraFields({ entity })}
		<div class="flex items-center justify-between">
			<label for="subdomains">Include subdomains</label>
			<Switch id="subdomains" bind:checked={entity.include_subdomains} />
		</div>
	{/snippet}
	{#snippet extraHeaders()}<Table.Head>Subdomains</Table.Head>{/snippet}
	{#snippet extraCells({ entity })}
		<Table.Cell>{entity.include_subdomains ? "Yes" : "No"}</Table.Cell>
	{/snippet}
</RuleManager>
