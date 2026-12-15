-- Sustainability SQL Test Fixtures (Creedengo + CAST Highlight)
CREATE TABLE audit_events (
    event_id VARCHAR(64),
    payload TEXT
);

SELECT * FROM audit_events;

SELECT DISTINCT user_email
FROM users
WHERE LOWER(user_email) LIKE '%@example.com'
  AND status != 'deleted';

UPDATE orders SET archived = 1;

DECLARE item_cursor CURSOR FOR
SELECT id FROM orders WHERE id > 0;
