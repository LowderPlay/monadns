<script lang="ts">
	import { api, type DomainList } from "./api";
	import ListManager from "./ListManager.svelte";
	import * as Table from "$lib/components/ui/table";
	import { Switch } from "$lib/components/ui/switch";

	const initialNewEntity: DomainList = {
		url: "",
		update_interval_seconds: 86400,
		include_subdomains: true,
		last_updated: null,
		interface: null,
		priority: 0,
	};
</script>

<ListManager
	title="Domain list"
	addLabel="Add list"
	emptyMessage="No domain lists configured."
	fetchData={api.domainLists.all}
	addEntity={api.domainLists.save}
	removeEntity={api.domainLists.remove}
	syncEntity={api.domainLists.sync}
	reorderEntities={api.domainLists.reorder}
	{initialNewEntity}
	geoPrefix="geosite://"
>
	{#snippet extraFields({ entity, useGeo })}
		{#if !useGeo && !entity.url.startsWith("geosite://")}
			<div class="flex items-center justify-between">
				<label for="subdomains">Include subdomains</label>
				<Switch id="subdomains" bind:checked={entity.include_subdomains} />
			</div>
		{/if}
	{/snippet}
	{#snippet extraHeaders()}<Table.Head>Subdomains</Table.Head>{/snippet}
	{#snippet extraCells({ entity })}
		<Table.Cell>
			{entity.url.startsWith("geosite://") ? "—" : entity.include_subdomains ? "Yes" : "No"}
		</Table.Cell>
	{/snippet}
</ListManager>
