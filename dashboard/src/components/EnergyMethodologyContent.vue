<template>
  <div class="p-gutter-lg flex flex-col gap-gutter-md text-body-sm text-light-on-surface-variant">
    <section>
      <h3 class="font-semibold text-light-on-surface">Annual estimates</h3>
      <p>Ecoscan models CPU load, allocated memory and facility overhead for 8,760 hours.
        The current CLI adds 0.059 kWh per GB of network transport. Request count alone
        changes the rate per request. It does not set CPU load or traffic volume.</p>
    </section>
    <section>
      <h3 class="font-semibold text-light-on-surface">Deployment measurements</h3>
      <p>Use <code>ecoscan measure</code> with energy readings and successful requests
        from the same period. Include idle capacity and apply cooling overhead once.
        Check which equipment the readings cover and how shared energy was allocated.</p>
    </section>
    <section>
      <h3 class="font-semibold text-light-on-surface">Carbon per 1,000 successful requests</h3>
      <p>Multiply each interval’s kWh by its electricity intensity in g CO₂e/kWh.
        Sum the emissions, add allocated hardware emissions, then divide by successful
        requests and multiply by 1,000. Confirm potential savings with comparable
        before and after runs.</p>
    </section>
  </div>
</template>
