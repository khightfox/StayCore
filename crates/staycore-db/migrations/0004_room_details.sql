-- STAYCORE Migration v4: Room bed type, count, size, smoking policy, view, and amenities.
ALTER TABLE rooms ADD COLUMN bed_type TEXT;
ALTER TABLE rooms ADD COLUMN bed_count INTEGER NOT NULL DEFAULT 1;
ALTER TABLE rooms ADD COLUMN room_size_sqm INTEGER;
ALTER TABLE rooms ADD COLUMN smoking_policy TEXT NOT NULL DEFAULT 'non_smoking';
ALTER TABLE rooms ADD COLUMN view_type TEXT;
ALTER TABLE rooms ADD COLUMN amenities TEXT;
