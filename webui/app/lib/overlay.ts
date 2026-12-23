/** Anything open over the page, which Escape closes before it means something to the page. */
const OVER = 'dialog[open], [role=dialog], [role=menu], [role=listbox], [data-floating]'

export const somethingOpen = () => document.querySelector(OVER) !== null
