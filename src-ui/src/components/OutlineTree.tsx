import type { OutlineNode } from "../lib/types";

interface OutlineTreeProps {
  nodes: OutlineNode[];
  onNavigate: (page: number) => void;
}

/** Recursive outline (bookmark) tree. Clicking a leaf jumps to its page. */
export function OutlineTree({ nodes, onNavigate }: OutlineTreeProps) {
  if (nodes.length === 0) {
    return <p className="outline-empty">No outline</p>;
  }
  return (
    <nav className="outline" aria-label="document outline">
      <ul>
        {nodes.map((node, i) => (
          <OutlineItem key={`${node.title}-${i}`} node={node} onNavigate={onNavigate} />
        ))}
      </ul>
    </nav>
  );
}

function OutlineItem({ node, onNavigate }: { node: OutlineNode; onNavigate: (page: number) => void }) {
  const enabled = node.page !== null;
  return (
    <li>
      <button
        type="button"
        className="outline-item"
        disabled={!enabled}
        title={enabled ? `Go to page ${node.page}` : "no target"}
        onClick={() => {
          if (node.page !== null) onNavigate(node.page);
        }}
      >
        {node.title}
      </button>
      {node.children.length > 0 && (
        <ul>
          {node.children.map((child, i) => (
            <OutlineItem key={`${child.title}-${i}`} node={child} onNavigate={onNavigate} />
          ))}
        </ul>
      )}
    </li>
  );
}
