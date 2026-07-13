import { tools } from "../toolRegistry";
import type { ToolId } from "../types";

interface ToolRailProps {
  activeTool: ToolId;
  showSpkCoverageTool: boolean;
  onSelectTool: (toolId: ToolId) => void;
}

export function ToolRail({ activeTool, showSpkCoverageTool, onSelectTool }: ToolRailProps) {
  const visibleTools = tools.filter(
    (tool) => tool.id !== "spk-coverage" || showSpkCoverageTool,
  );

  return (
    <section className="panel tool-rail">
      <h2>Tools</h2>
      {visibleTools.map((tool) => (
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
