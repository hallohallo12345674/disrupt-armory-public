import { tools } from "../toolRegistry";
import type { ToolId } from "../types";

interface ToolRailProps {
  activeTool: ToolId;
  onSelectTool: (toolId: ToolId) => void;
}

export function ToolRail({ activeTool, onSelectTool }: ToolRailProps) {
  return (
    <section className="panel tool-rail">
      <h2>Tools</h2>
      {tools.map((tool) => (
        <button
          key={tool.id}
          className={tool.id === activeTool ? "tool active" : "tool"}
          onClick={() => onSelectTool(tool.id)}
          title={tool.description}
        >
          {tool.label}
        </button>
      ))}
    </section>
  );
}

