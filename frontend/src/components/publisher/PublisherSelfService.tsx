"use client";

import { useState } from "react";
import {
  useJoinNetwork,
  useHeartbeat,
  useDeactivateNode,
} from "@/hooks/useContract";

export function PublisherSelfService() {
  const [nodeType, setNodeType] = useState(0);
  const [capacity, setCapacity] = useState("1000");
  const [minCpm, setMinCpm] = useState("100");
  const [zone, setZone] = useState("global");
  const [categories, setCategories] = useState("general");
  const { joinNetwork, isPending: joining } = useJoinNetwork();
  const { heartbeat, isPending: pinging } = useHeartbeat();
  const { deactivateNode, isPending: deactivating } = useDeactivateNode();

  return (
    <section className="bg-white rounded-lg border p-4 mb-6">
      <h2 className="text-lg font-semibold mb-3">Publisher Network</h2>
      <div className="flex flex-wrap gap-2 items-end">
        <label className="text-sm">
          Node type
          <select
            className="block border rounded px-2 py-1"
            value={nodeType}
            onChange={(e) => setNodeType(Number(e.target.value))}
          >
            <option value={0}>Standard</option>
            <option value={1}>Premium</option>
            <option value={2}>Enterprise</option>
          </select>
        </label>
        <label className="text-sm">
          Capacity
          <input
            className="block border rounded px-2 py-1"
            value={capacity}
            onChange={(e) => setCapacity(e.target.value)}
          />
        </label>
        <label className="text-sm">
          Min CPM
          <input
            className="block border rounded px-2 py-1"
            value={minCpm}
            onChange={(e) => setMinCpm(e.target.value)}
          />
        </label>
        <label className="text-sm">
          Zone
          <input
            className="block border rounded px-2 py-1"
            value={zone}
            onChange={(e) => setZone(e.target.value)}
          />
        </label>
        <label className="text-sm">
          Categories (comma-separated)
          <input
            className="block border rounded px-2 py-1"
            value={categories}
            onChange={(e) => setCategories(e.target.value)}
          />
        </label>
        <button
          type="button"
          disabled={joining}
          className="px-3 py-2 bg-blue-600 text-white rounded"
          onClick={() =>
            joinNetwork({
              nodeType,
              capacity: Number(capacity),
              minCpm: Number(minCpm),
              geographicZone: zone,
              contentCategories: categories
                .split(",")
                .map((c) => c.trim())
                .filter(Boolean),
            })
          }
        >
          Join network
        </button>
        <button
          type="button"
          disabled={pinging}
          className="px-3 py-2 border rounded"
          onClick={() => heartbeat()}
        >
          Heartbeat
        </button>
        <button
          type="button"
          disabled={deactivating}
          className="px-3 py-2 border border-red-300 text-red-700 rounded"
          onClick={() => deactivateNode()}
        >
          Deactivate
        </button>
      </div>
    </section>
  );
}
