import type { ToolDefinition } from "./types";

export const tools: ToolDefinition[] = [
  {
    id: "weapon-xml",
    label: "Weapon XML Tool",
    description: "Inspect, edit, and generate weapon XML data.",
  },
  {
    id: "item-xml",
    label: "Item XML Tool",
    description: "Inspect and edit Watch Dogs 1 item XML data.",
  },
  {
    id: "entity-library",
    label: "Entity Library Tool",
    description: "Inspect EntityLibrary XML and EntityReference entries.",
  },
  {
    id: "spk-xml",
    label: "SPK XML Converter",
    description: "Convert Watch Dogs 1 SPK files to structured XML.",
  },
  {
    id: "spk-coverage",
    label: "SPK Coverage Testing",
    description: "Scan large SPK corpora for parser and conversion coverage.",
  },
];

