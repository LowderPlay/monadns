<script lang="ts">
	import Trash2 from "@lucide/svelte/icons/trash-2";
	import { Button, buttonVariants } from "$lib/components/ui/button";
	import * as Dialog from "$lib/components/ui/dialog";
	let { name, remove }: { name: string; remove: () => Promise<void> } = $props();
	let open = $state(false);
</script>

<Dialog.Root bind:open>
	<Dialog.Trigger
		aria-label="Delete {name}"
		title="Delete"
		class={buttonVariants({ variant: "ghost", size: "icon", class: "danger" })}
	>
		<Trash2 />
	</Dialog.Trigger>
	<Dialog.Content class="p-6">
		<Dialog.Header>
			<Dialog.Title>Delete entry?</Dialog.Title>
			<Dialog.Description class="break-all">This will remove {name} from MonaDNS.</Dialog.Description>
		</Dialog.Header>
		<div class="flex justify-end gap-2">
			<Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
			<Button
				variant="destructive"
				onclick={() => {
					open = false;
					void remove();
				}}
			>
				Delete
			</Button>
		</div>
	</Dialog.Content>
</Dialog.Root>
